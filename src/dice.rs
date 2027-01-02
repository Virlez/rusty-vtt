//! Rusty VTT boundary: local limits, historical chat shape and Rollz's native engine.
use crate::bad;
use axum::http::StatusCode;
use futures_util::FutureExt;
use rollz_core::{RollMode, Token, TotalKind, evaluate_tokens, parse_formula};
use serde::Serialize;
use std::future::ready;

type Error = (StatusCode, String);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Roll {
    pub(crate) formula: String,
    pub(crate) total: i64,
    pub(crate) detail: String,
    total_kind: TotalKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    random_source: Option<&'static str>,
}

fn successes(n: i64) -> String {
    format!("{n} {}", if n == 1 { "réussite" } else { "réussites" })
}

impl Roll {
    pub(crate) fn display_total(&self) -> String {
        match self.total_kind {
            TotalKind::Total => self.total.to_string(),
            TotalKind::Successes => successes(self.total),
        }
    }
}

fn entropy_error() -> Error {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "Générateur de dés indisponible".into(),
    )
}

pub(crate) fn draw(count: u32, sides: u32) -> Result<Vec<u32>, Error> {
    rollz_core::crypto_draw(count, sides).map_err(|_| entropy_error())
}

pub(crate) fn one(sides: i64) -> Result<i64, Error> {
    let sides = u32::try_from(sides).map_err(|_| bad("Nombre de faces invalide"))?;
    if !(2..=100_000).contains(&sides) {
        return Err(bad("Nombre de faces invalide"));
    }
    Ok(i64::from(draw(1, sides)?[0]))
}

fn tokens(formula: &str) -> Result<Vec<Token>, Error> {
    // Rollz requests require dice. Legacy Rusty also accepted numerical arithmetic;
    // parse those with a sentinel die, then remove it before evaluation/drawing.
    let constant = !formula.contains('d');
    let input = if constant {
        format!("{formula}+1d2")
    } else {
        formula.to_owned()
    };
    let invalid = || bad("Formule attendue : 1d20+5, 2d6-1 ou 5d6>=4");
    if formula.is_empty() {
        return Err(invalid());
    }
    let mut tokens = parse_formula(&input).map_err(|_| invalid())?;
    if constant {
        tokens.pop();
    }
    if tokens.is_empty() {
        return Err(invalid());
    }
    let mut dice_count = 0u32;
    for (i, token) in tokens.iter().enumerate() {
        let raw = match token {
            Token::Dice {
                count, sides, raw, ..
            } => {
                dice_count = dice_count.saturating_add(count.unsigned_abs());
                if dice_count > 100 || !(2..=100_000).contains(sides) {
                    return Err(bad("Limites : 100 dés, 2 à 100000 faces"));
                }
                raw
            }
            Token::Modifier { value, raw } => {
                if value.unsigned_abs() > 1_000_000 {
                    return Err(bad("Modificateur trop grand"));
                }
                raw
            }
        };
        // Unlike Rollz's permissive tokenizer, Rusty requires operators between terms.
        if i > 0 && !raw.starts_with(['+', '-']) {
            return Err(invalid());
        }
    }
    Ok(tokens)
}

// A single side-effect-free validation path for both the roll and macro editor.
fn normalize_and_parse(formula: &str) -> Result<(String, Vec<Token>), Error> {
    let formula: String = formula
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{feff}')
        .collect();
    if formula.len() > 80 {
        return Err(bad("Formule trop longue"));
    }
    let tokens = tokens(&formula)?;
    Ok((formula, tokens))
}

pub(crate) fn validate_formula(formula: &str) -> Result<(), Error> {
    normalize_and_parse(formula).map(|_| ())
}

pub(crate) fn roll(formula: &str) -> Result<Roll, Error> {
    roll_with_draw(formula, Some("crypto"), rollz_core::crypto_draw)
}

// The only injectable boundary is entropy; parser, engine and rendering remain real.
fn roll_with_draw(
    formula: &str,
    source: Option<&'static str>,
    mut draw: impl FnMut(u32, u32) -> rollz_core::Result<Vec<u32>>,
) -> Result<Roll, Error> {
    let (formula, tokens) = normalize_and_parse(formula)?;
    // The pinned native engine only awaits the supplied provider. `ready` keeps
    // evaluation in this synchronous world transaction without blocking a runtime.
    let result = evaluate_tokens(&tokens, RollMode::default(), |count, sides| {
        ready(draw(count, sides))
    })
    .now_or_never()
    .ok_or_else(entropy_error)?
    .map_err(|_| entropy_error())?;
    let details: Vec<String> = result
        .tokens
        .iter()
        .zip(&result.token_results)
        .map(|(token, detail)| match (token, detail) {
            (
                Token::Dice {
                    count,
                    sides,
                    success_threshold,
                    reroll_at_or_below,
                    ..
                },
                Some(d),
            ) => {
                let sign = if *count < 0 { '-' } else { '+' };
                let mut text = format!(
                    "{sign}1 {}d{sides}: {:?}",
                    count.unsigned_abs(),
                    d.final_rolls
                );
                if let Some(threshold) = reroll_at_or_below {
                    text.push_str(&format!(
                        " (relance ≤{threshold}, initiaux {:?})",
                        d.original_rolls
                    ));
                }
                if let Some(threshold) = success_threshold {
                    text.push_str(&format!(
                        " (≥{threshold} : {})",
                        successes(i64::from(d.success_count))
                    ));
                }
                text
            }
            (Token::Modifier { value, .. }, _) => format!("{value:+}"),
            _ => String::new(),
        })
        .collect();
    let has_dice = tokens
        .iter()
        .any(|token| matches!(token, Token::Dice { .. }));
    Ok(Roll {
        formula,
        total: result.total,
        detail: details.join(" ; "),
        total_kind: result.total_kind,
        random_source: if has_dice { source } else { None },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use serde_json::json;

    // Explicit tape: every draw must have the intended dimensions and all
    // supplied batches must be consumed. No RNG or evaluator mock.
    fn fixed(formula: &str, draws: &[(u32, &[u32])]) -> Roll {
        let mut tape = draws.iter();
        let result = roll_with_draw(formula, None, |count, sides| {
            let (expected_sides, numbers) = tape.next().expect("unexpected extra draw");
            assert_eq!(sides, *expected_sides, "{formula}");
            assert_eq!(count as usize, numbers.len(), "{formula}");
            Ok(numbers.to_vec())
        })
        .unwrap();
        assert!(tape.next().is_none(), "unused draw for {formula}");
        result
    }

    #[test]
    fn signed_mixed_dice_and_same_size_groups_keep_their_own_values() {
        let roll = fixed("2d6+1d8-3", &[(6, &[2, 5]), (8, &[8])]);
        assert_eq!(roll.total, 12);
        assert_eq!(roll.detail, "+1 2d6: [2, 5] ; +1 1d8: [8] ; -3");
        let roll = fixed("-2d6+1d6-4", &[(6, &[1, 6, 4])]);
        assert_eq!(roll.total, -7);
        assert_eq!(roll.detail, "-1 2d6: [1, 6] ; +1 1d6: [4] ; -4");
        assert_eq!(roll.display_total(), "-7");
    }

    #[test]
    fn threshold_is_inclusive_and_success_totals_are_not_sums() {
        let roll = fixed("5d6>=4", &[(6, &[1, 3, 4, 5, 6])]);
        assert_eq!(roll.total, 3);
        assert_eq!(roll.total_kind, TotalKind::Successes);
        assert_eq!(roll.display_total(), "3 réussites");
        assert!(roll.detail.contains("≥4 : 3 réussites"));
        let one = fixed("d6>=4", &[(6, &[4])]);
        assert_eq!(one.display_total(), "1 réussite");
        let zero = fixed("3d6>=7", &[(6, &[1, 5, 6])]);
        assert_eq!(zero.display_total(), "0 réussites");
        let max = fixed("d100000>=4294967295", &[(100000, &[100000])]);
        assert_eq!(max.total, 0);
    }

    #[test]
    fn rerolls_once_including_another_low_value_and_calculates_only_final_dice() {
        let roll = fixed("3d6R2>=4", &[(6, &[1, 2, 6]), (6, &[2, 4])]);
        assert_eq!(roll.total, 2);
        assert!(roll.detail.contains("[2, 4, 6]"));
        assert!(roll.detail.contains("initiaux [1, 2, 6]"));
        assert!(roll.detail.contains("≥4 : 2 réussites"));
        assert_eq!(roll.display_total(), "2 réussites");
        // Both rerolled; the resulting 1 must not cause another draw.
        let once = fixed("2d6R1", &[(6, &[1, 1]), (6, &[1, 6])]);
        assert_eq!(once.total, 7);
        assert!(once.detail.contains("[1, 6]"));
        // No dice qualifies, so no reroll batch may be requested.
        let kept = fixed("3d6R2", &[(6, &[3, 4, 6])]);
        assert_eq!(kept.total, 13);
        let reversed = fixed("3d6>=4R2", &[(6, &[1, 2, 6]), (6, &[2, 4])]);
        assert_eq!(reversed.total, 2);
    }

    #[test]
    fn mixed_threshold_and_regular_dice_do_not_mislabel_the_total() {
        let roll = fixed("2d6>=4+1d8-3", &[(6, &[3, 4]), (8, &[8])]);
        assert_eq!(roll.total, 6);
        assert_eq!(roll.total_kind, TotalKind::Total);
        assert_eq!(roll.display_total(), "6");
        let signed = fixed("-2d6>=4+3", &[(6, &[4, 6])]);
        assert_eq!(signed.total, 1);
        assert_eq!(signed.display_total(), "1 réussite");
    }

    #[test]
    fn accepted_capacity_boundaries_and_maximum_reroll_budget() {
        let max = vec![100_000; 100];
        assert_eq!(
            fixed("100d100000+1000000", &[(100000, &max)]).total,
            11_000_000
        );
        assert_eq!(
            fixed("-100d100000-1000000", &[(100000, &max)]).total,
            -11_000_000
        );
        assert_eq!(fixed("1d2", &[(2, &[2])]).total, 2);
        let low = vec![1; 100];
        let high = vec![6; 100];
        assert_eq!(fixed("100d6R6>=4", &[(6, &low), (6, &high)]).total, 100);
        assert_eq!(fixed("+1000000-1000000", &[]).total, 0);
        let eighty = "+1".repeat(40);
        assert_eq!(eighty.len(), 80);
        assert_eq!(fixed(&eighty, &[]).total, 40);
    }

    #[test]
    fn rejected_inputs_never_consume_entropy() {
        let too_long = "1".to_owned() + &"+1".repeat(40);
        let invalid = [
            "",
            " ",
            "0d6",
            "d0",
            "d1",
            "d100001",
            "d4294967296",
            "101d6",
            "50d6+51d8",
            "-100d6-1d6",
            "2147483648d6",
            "4294967295d6",
            "d6+1000001",
            "d6-1000001",
            "9223372036854775808",
            "d6R0",
            "d6R7",
            "d6R1R2",
            "d6>=0",
            "d6>=2>=3",
            "d6>=4294967296",
            "d6>4",
            "d6<=4",
            "d6=4",
            "d6%2",
            "d",
            "2d",
            "d-6",
            "1d6d8",
            "d6++1",
            "d6--1",
            "d6+-1",
            "d6+",
            "42+",
            "-",
            "d6;d8",
            "2x d6",
            "(d6)",
            "1e3",
            "é",
            "１d6",
            "d6\0",
            "d6👾",
            &too_long,
        ];
        for formula in invalid {
            let err = roll_with_draw(formula, None, |_, _| {
                panic!("invalid formula consumed entropy: {formula:?}")
            })
            .unwrap_err();
            assert_eq!(err.0, StatusCode::BAD_REQUEST, "{formula:?}");
        }
    }

    #[test]
    fn whitespace_and_case_normalization_preserve_the_formula_shown_to_players() {
        let result = fixed(" \t2D6\n>=4 ", &[(6, &[3, 4])]);
        assert_eq!(result.formula, "2d6>=4");
        assert_eq!(result.total, 1);
    }

    #[test]
    fn wrong_rng_payloads_and_provider_failures_are_not_successful_rolls() {
        for payload in [vec![], vec![1], vec![1, 2, 3], vec![0, 6], vec![1, 7]] {
            let error = roll_with_draw("2d6", None, |_, _| Ok(payload.clone())).unwrap_err();
            assert_eq!(error.0, StatusCode::INTERNAL_SERVER_ERROR);
        }
        let error = roll_with_draw("2d6", None, |_, _| {
            Err(rollz_core::RollError("indisponible".into()))
        })
        .unwrap_err();
        assert_eq!(error.0, StatusCode::INTERNAL_SERVER_ERROR);
        let pure = serde_json::to_value(fixed("3-1", &[])).unwrap();
        assert_eq!(pure["total"], json!(2));
        assert!(pure.get("randomSource").is_none());
        let real = serde_json::to_value(roll("d6").unwrap()).unwrap();
        assert_eq!(real["randomSource"], "crypto");
    }

    #[test]
    fn direct_draw_respects_dimensions_and_rejects_invalid_requests() {
        // Independent, deterministic assertions: the values are random, but their
        // count and inclusive bounds are not. A constant single die cannot pass.
        for (count, sides) in [(1, 2), (4, 6), (100, 100_000)] {
            let values = draw(count, sides).unwrap();
            assert_eq!(values.len(), count as usize);
            assert!(values.iter().all(|value| (1..=sides).contains(value)));
        }
        for (count, sides) in [(0, 6), (4, 0), (10_002, 6)] {
            assert_eq!(
                draw(count, sides).unwrap_err().0,
                StatusCode::INTERNAL_SERVER_ERROR
            );
        }
    }

    #[test]
    fn single_die_rejects_invalid_faces_without_sampling() {
        for sides in [i64::MIN, -1, 0, 1, 100_001, i64::MAX] {
            assert_eq!(one(sides).unwrap_err().0, StatusCode::BAD_REQUEST);
        }
        for sides in [2, 20, 100_000] {
            assert!((1..=sides).contains(&one(sides).unwrap()));
        }
    }

    #[test]
    fn macro_validation_rejects_invalid_formulas_and_accepts_boundaries() {
        for valid in ["1d2", "100d100000", "-2d6r1>=4+1000000", "3-1"] {
            assert!(validate_formula(valid).is_ok(), "{valid}");
        }
        let at_limit = "+1".repeat(40);
        assert!(validate_formula(&at_limit).is_ok());
        let past_limit = format!("1{at_limit}");
        for invalid in [
            "",
            "d1",
            "101d6",
            "d6+1000001",
            "d6r7",
            "d6++1",
            &past_limit,
        ] {
            assert_eq!(
                validate_formula(invalid).unwrap_err().0,
                StatusCode::BAD_REQUEST,
                "{invalid}"
            );
        }
    }

    proptest! {
        #[test]
        fn generated_mixed_signed_formula_matches_independent_math(a in 1u32..=6,b in 1u32..=6,c in 1u32..=8,modifier in -1000i64..=1000) {
            let formula=format!("2d6>=4-1d8{modifier:+}");
            let result=fixed(&formula,&[(6,&[a,b]),(8,&[c])]);
            let expected=i64::from(a>=4)+i64::from(b>=4)-i64::from(c)+modifier;
            prop_assert_eq!(result.total,expected);
            prop_assert_eq!(result.total_kind,TotalKind::Total);
        }
    }
}
