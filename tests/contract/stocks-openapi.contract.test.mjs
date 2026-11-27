import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';

function readOpenApi() {
  return JSON.parse(readFileSync('apis/open-api/stocks/openapi.json', 'utf8'));
}

const RANKINGS_PATH = '/open/v3/api/stocks/rankings';

test('the ranking operation is published with a closed metric and order set', () => {
  const document = readOpenApi();
  const operation = document.paths?.[RANKINGS_PATH]?.get;
  assert.ok(operation, `${RANKINGS_PATH} must be published`);

  const parameters = new Map(
    (operation.parameters ?? []).map((parameter) => [parameter.name, parameter]),
  );

  // The store builds its `ORDER BY` from a constant chosen by these two values, so
  // they must stay enums: a free-form `metric` would let a caller steer the sort.
  const metric = parameters.get('metric');
  assert.ok(metric, 'metric parameter must exist');
  assert.equal(metric.schema.type, 'string');
  assert.deepEqual(metric.schema.enum, ['change', 'market_cap', 'amount']);
  assert.equal(metric.schema.default, 'change');

  const order = parameters.get('order');
  assert.ok(order, 'order parameter must exist');
  assert.equal(order.schema.type, 'string');
  assert.deepEqual(order.schema.enum, ['asc', 'desc']);
  assert.equal(order.schema.default, 'desc');

  // Paging bounds match the handler clamp, so the contract cannot promise a page
  // size the server refuses.
  const pageSize = parameters.get('page_size');
  assert.equal(pageSize.schema.maximum, 200);
  assert.equal(pageSize.schema.minimum, 1);

  assert.ok(parameters.has('market_code'), 'market_code filter must exist');
});

test('every published stocks path carries an operation id', () => {
  const document = readOpenApi();
  for (const [path, operations] of Object.entries(document.paths ?? {})) {
    for (const [method, operation] of Object.entries(operations)) {
      assert.ok(
        typeof operation.operationId === 'string' && operation.operationId.length > 0,
        `${method.toUpperCase()} ${path} is missing an operationId`,
      );
    }
  }
});
