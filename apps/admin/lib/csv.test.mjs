import test from 'node:test';
import assert from 'node:assert/strict';
import { toCsv } from './csv.ts';

const cols = [{ key: 'a', label: 'Alpha' }, { key: 'b', label: 'Beta' }];

test('toCsv: plain rows join with CRLF', () => {
  const out = toCsv([{ a: 1, b: 'x' }, { a: 2, b: null }], cols);
  assert.equal(out, 'Alpha,Beta\r\n1,x\r\n2,');
});

test('toCsv: quotes cells containing comma/quote/newline', () => {
  const out = toCsv([{ a: 'he said "hi"', b: 'x,y\nz' }], cols);
  assert.equal(out, 'Alpha,Beta\r\n"he said ""hi""","x,y\nz"');
});

test('toCsv: formula-injection guard prefixes = + - @ and tab', () => {
  const out = toCsv([{ a: '=cmd()', b: '+SUM(1)' }, { a: '@ref', b: '\tevil' }], cols);
  assert.equal(out, "Alpha,Beta\r\n'=cmd(),'+SUM(1)\r\n'@ref,'\tevil");
});

test('toCsv: guard applies to strings only — numbers stay numeric', () => {
  const out = toCsv([{ a: -500, b: '-500' }, { a: '=SUM(A1)', b: 12n }], cols);
  assert.equal(out, "Alpha,Beta\r\n-500,'-500\r\n'=SUM(A1),12");
});
