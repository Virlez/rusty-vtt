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

pub(crate) fn roll(formula: &str) -> Result<Roll, Error> {
    let formula = formula.to_lowercase().replace(' ', "");
    if formula.len() > 80 {
        return Err(bad("Formule trop longue"));
    }
    let tokens = tokens(&formula)?;
    // The pinned native engine only awaits the supplied provider. `ready` keeps
    // evaluation in this synchronous world transaction without blocking a runtime.
    let result = evaluate_tokens(&tokens, RollMode::default(), |count, sides| {
        ready(rollz_core::crypto_draw(count, sides))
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
        random_source: has_dice.then_some("crypto"),
    })
}
