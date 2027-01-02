import { test, expect } from '../fixtures/table.js';

// Parse the published detail (not Rollz's token API): independently recompute
// from the actual displayed dice, so a wrong sum, threshold or sign fails.
function displayedDice(detail) {
  return [...detail.matchAll(/([+-])1 (\d+)d(\d+): (\[[^\]]*\])/g)].map(m => ({
    sign: m[1], count: Number(m[2]), sides: Number(m[3]), dice: JSON.parse(m[4]),
  }));
}

test('formules complexes et limites : détail, calcul indépendant et rendu identique', async ({ table }) => {
  const gm = await table.open(), player = await table.open('player');
  await player.chat('/r 6d6R6>=4-1d8+3');
  await expect(gm.panel.locator('.roll')).toHaveCount(1);
  const result = (await gm.state()).world.messages.at(-1);
  const groups = displayedDice(result.roll.detail);
  expect(groups).toHaveLength(2);
  expect(groups[0]).toMatchObject({sign: '+', count: 6, sides: 6});
  expect(groups[1]).toMatchObject({sign: '-', count: 1, sides: 8});
  expect(groups[0].dice).toHaveLength(6);
  expect(groups[1].dice).toHaveLength(1);
  for (const group of groups) for (const n of group.dice) {
    expect(n).toBeGreaterThanOrEqual(1);
    expect(n).toBeLessThanOrEqual(group.sides);
  }
  const originals = JSON.parse(result.roll.detail.match(/initiaux (\[[^\]]*\])/)[1]);
  expect(originals).toHaveLength(6); // R6 must reroll every original exactly once.
  const expected = groups[0].dice.filter(n => n >= 4).length - groups[1].dice[0] + 3;
  expect(result.roll.total).toBe(expected);
  expect(result.roll.totalKind).toBe('total');
  await expect(gm.panel.locator('.roll strong').last()).toHaveText(String(expected));
  expect((await player.state()).world.messages.at(-1)).toEqual(result);

  await player.chat('/r 100d100000');
  await expect(gm.panel.locator('.roll')).toHaveCount(2);
  const max = (await gm.state()).world.messages.at(-1).roll;
  const [group] = displayedDice(max.detail);
  expect(group).toMatchObject({count:100, sides:100000});
  expect(group.dice).toHaveLength(100);
  expect(group.dice.every(n => Number.isInteger(n) && n >= 1 && n <= 100000)).toBe(true);
  expect(max.total).toBe(group.dice.reduce((a,b) => a+b, 0));
  await expect(gm.panel.locator('.roll strong').last()).toHaveText(String(max.total));
  expect(await gm.panel.evaluate(el => el.scrollWidth <= el.clientWidth + 1)).toBe(true);

  for (const malformed of ['101d6', '50d6+51d8', 'd1', 'd100001', 'd6+1000001', 'd6-1000001', 'd6R0', 'd6R7', 'd6>=0', 'd6>=2>=3', 'd6d8', 'd6++1', '1d6;1d8', '2x d6']) {
    const response = await player.page.request.post('/api/action', {data:{kind:'roll',formula:malformed}});
    expect(response.status(), malformed).toBe(400);
    expect((await gm.state()).world.messages).toHaveLength(2);
  }
  await player.chat('/r 2d6+1');
  await expect(gm.panel.locator('.roll')).toHaveCount(3); // Rejection does not break chat.
});

test('une commande incomplète ou multiligne reste un jet, jamais un message public', async ({ table }) => {
  const gm = await table.open(), player = await table.open('player');
  await player.chat('/blindroll');
  await expect(player.page.getByRole('status')).not.toBeEmpty();
  await expect(player.page.getByRole('textbox',{name:'Message',exact:true})).toHaveValue('/blindroll');
  expect((await gm.state()).world.messages).toHaveLength(0);
  expect((await player.state()).world.messages).toHaveLength(0);
  await player.chat('/blindroll 2d6\n>=4');
  await expect(gm.panel.locator('.roll')).toHaveCount(1);
  const result = (await gm.state()).world.messages.at(-1);
  expect(result.mode).toBe('blind');
  expect(result.roll.formula).toBe('2d6>=4');
  const [group] = displayedDice(result.roll.detail);
  expect(result.roll.total).toBe(group.dice.filter(n=>n>=4).length);
  expect((await player.state()).world.messages).toHaveLength(0);
});

test('une macro invalide ne remplace pas un raccourci fonctionnel', async ({ table }) => {
  const gm = await table.open();
  const slot = gm.page.locator('#macro-slots button').first();
  await slot.click({button:'right'});
  await gm.modal.getByLabel('Formule de dés (vide pour effacer)').fill('2d6R1>=4');
  await gm.save();
  await expect(slot).toContainText('2d6R1');
  await slot.click({button:'right'});
  for (const malformed of ['0d6', '101d6', 'd6R7', 'd6+', 'd6>=0']) {
    await gm.modal.getByLabel('Formule de dés (vide pour effacer)').fill(malformed);
    const rejected = gm.page.waitForResponse(r => r.url().endsWith('/api/roll/validate') && r.request().method()==='POST');
    await gm.modal.getByRole('button',{name:'Enregistrer',exact:true}).click();
    expect((await rejected).status(), malformed).toBe(400);
    await expect(gm.modal.locator('#modal-error')).not.toBeEmpty();
    await expect(gm.modal).toBeVisible();
    await expect(slot).toContainText('2d6R1');
  }
  expect((await gm.state()).world.messages).toHaveLength(0);
  await gm.page.reload();
  await expect(slot).toContainText('2d6R1');
  await slot.click();
  await expect(gm.panel.locator('.roll')).toHaveCount(1);
  const roll = (await gm.state()).world.messages.at(-1).roll;
  expect(roll.formula).toBe('2d6r1>=4');
  expect(roll.total).toBe(displayedDice(roll.detail)[0].dice.filter(n=>n>=4).length);
});


test('validation API : auth, limite de taille, types, état inchangé et quotas', async ({table, page}) => {
  const gm = await table.open(), player = await table.open('player');
  const url=table.url+'/api/roll/validate';
  const unauthenticated=await page.request.post(url,{data:{formula:'d6'}});
  expect(unauthenticated.status()).toBe(401);
  const before=await gm.state();
  for (const formula of ['2d6r1>=4-1d8+3','100d100000','+1'.repeat(40)]) {
    const response=await player.page.request.post(url,{data:{formula}});
    expect(response.status(),formula).toBe(200);
    expect(await response.json()).toEqual({valid:true});
  }
  for (const formula of [null,123,{},[], '1'+'+1'.repeat(40), 'd6r0', '101d6']) {
    expect((await player.page.request.post(url,{data:{formula}})).status()).toBe(400);
  }
  expect((await player.page.request.post(url,{data:{formula:'x'.repeat(5000)}})).status()).toBe(413);
  expect(await gm.state()).toEqual(before); // no persistence, revision, or chat change
  // 3 successful + 7 bad requests consumed 10 of the shared 120/min budget;
  // the oversize body is rejected before the route handler.
  for (let i=0;i<110;i++) expect((await player.page.request.post(url,{data:{formula:'d6'}})).status()).toBe(200);
  expect((await player.page.request.post(url,{data:{formula:'d6'}})).status()).toBe(429);
  expect((await player.page.request.post(table.url+'/api/action',{data:{kind:'roll',formula:'d6'}})).status()).toBe(429);
  expect(await gm.state()).toEqual(before);
  // GM has an independent session budget.
  expect((await gm.page.request.post(url,{data:{formula:'d6'}})).status()).toBe(200);
});

test('la formule maximale de 80 caractères reste lisible sur une fenêtre étroite', async ({table}) => {
  const gm=await table.open();
  await gm.page.setViewportSize({width:1024,height:768});
  const formula='+1'.repeat(40);
  await gm.chat('/r '+formula);
  await expect(gm.panel.locator('.roll strong')).toHaveText('40');
  await expect(gm.panel.locator('.roll small')).toHaveText(formula);
  expect(await gm.panel.locator('.roll small').evaluate(el=>el.scrollWidth<=el.clientWidth+1)).toBe(true);
  expect(await gm.panel.evaluate(el=>el.scrollWidth<=el.clientWidth+1)).toBe(true);
});

test('réussites à zéro, au singulier et négatives : rendu et texte identiques', async ({table}) => {
  const gm = await table.open(), player = await table.open('player');
  const cases = [
    ['1d2>=1', 1, '1 réussite'],
    ['2d2>=3', 0, '0 réussites'],
    ['-1d2>=1', -1, '-1 réussites'],
    ['2-3', -1, '-1'],
  ];
  for (const [index, [formula, total, display]] of cases.entries()) {
    await player.chat('/r ' + formula);
    await expect(gm.panel.locator('.roll')).toHaveCount(index + 1);
    for (const app of [gm, player]) {
      await expect(app.panel.locator('.roll strong').last()).toHaveText(display);
      await expect(app.panel.locator('.entry-text').last()).toHaveText(`${formula} = ${display}`);
      const message = (await app.state()).world.messages.at(-1);
      expect(message.roll.total).toBe(total);
      expect(message.roll.totalKind).toBe(formula.includes('>=') ? 'successes' : 'total');
    }
  }
});

test('les alias des jets privés respectent leur visibilité malgré le sélecteur public', async ({table}) => {
  const gm = await table.open(), player = await table.open('player');
  const stateCases = [
    ['/GMR 1d2>=1', 'gm', 1, 1],
    ['/br 1d2>=1', 'blind', 2, 1],
    ['/sr 1d2>=1', 'self', 2, 2],
  ];
  for (const [command, visibility, gmCount, playerCount] of stateCases) {
    await player.chat(command);
    await expect(gm.panel.locator('.roll')).toHaveCount(gmCount);
    await expect(player.panel.locator('.roll')).toHaveCount(playerCount);
    const gmMessages = (await gm.state()).world.messages;
    const playerMessages = (await player.state()).world.messages;
    expect(gmMessages).toHaveLength(gmCount);
    expect(playerMessages).toHaveLength(playerCount);
    const visible = visibility === 'self' ? playerMessages : gmMessages;
    expect(visible.at(-1).mode).toBe(visibility);
    expect(visible.at(-1).roll.total).toBe(1);
  }
  await player.page.reload();
  await expect(player.panel.locator('.roll')).toHaveCount(2);
  expect((await player.state()).world.messages.map(message => message.mode)).toEqual(['gm', 'self']);
});
