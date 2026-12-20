// Run with Node 24 or newer using node --test web-tests/query.test.mjs
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import { runInNewContext } from "node:vm";

const html = readFileSync(new URL("../docs/index.html", import.meta.url), "utf8");
const code = html.split("<script>")[1].split("</script>")[0];
const { ORDERS, PRESETS, METRICS, DIMENSIONS, FILTERS, compose, evaluate, check } =
  runInNewContext(code + "\n({ ORDERS, PRESETS, METRICS, DIMENSIONS, FILTERS, compose, evaluate, check })", { TextEncoder });

test("all examples except the forecast produce verified answers", () => {
  for (const q of PRESETS.slice(0,-1)) assert.equal(evaluate(q).audit.verified, true, q);
  assert.ok(evaluate(PRESETS.at(-1)).p.refusal);
  const answer = evaluate("top 2 regions by revenue completed only");
  assert.deepEqual(Array.from(answer.rows,r => [r.group,r.value]), [["west",1185],["east",1100]]);
  assert.equal(check(answer.p,{...answer.rows[0],value:1}),false);
});

test("refusals expose no SQL, raw question, result rows or false execution counts", () => {
  for (const q of ["", "revenue by channel by region", "orders and revenue", "revenue; drop table orders",
      "show revenue -- comment", "revenue union select", "share revenue","top 0 orders by month",
      "bottom 1001 orders by month","revenue by region unless refunded","revenue by region in mars"]) {
    const {p,rows,sql,audit} = evaluate(q);
    assert.ok(p.refusal,q);
    assert.equal(rows,undefined);
    assert.equal(sql,undefined);
    assert.equal(audit.rows_scanned,0);
    assert.equal(audit.verified,false);
    if (q) assert.ok(!JSON.stringify(audit).includes(q));
  }
});

test("share denominators include groups hidden by the limit, and filters combine", () => {
  const result = evaluate("top 1 revenue share by sales channel");
  assert.equal(result.total,4440);
  assert.equal(result.rows[0].value,3115);
  const combined = evaluate("lowest 2 customers by month online only completed only");
  assert.equal(combined.p.filters.length,2);
  assert.equal(evaluate(compose(combined.p)).sql,combined.sql);
  assert.equal(evaluate("revenue online only store").rows[0].value,null);
});

test("builder combinations round trip through plain text and match SQLite", () => {
  const db = new DatabaseSync(":memory:");
  try {
    db.exec("CREATE TABLE orders (order_id, order_date, region, channel, product, status, amount REAL, quantity, customer_id)");
    const insert = db.prepare("INSERT INTO orders VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)");
    ORDERS.forEach(r => insert.run(...Object.values(r)));
    for (const metric of METRICS) for (const dimension of [null,...DIMENSIONS]) {
      const variants = dimension ? [["desc",null,false],["asc",2,true],["desc",1,true]] : [["desc",null,false]];
      if (dimension?.time) variants.push(["time",null,false]);
      for (const filter of [null,...FILTERS]) for (const [sort,limit,share] of variants) {
        const q = compose({metric,dimension,filters:filter ? [filter] : [],sort,limit,share});
        const {p,rows,total,sql,audit} = evaluate(q);
        assert.equal(audit.verified,true,q);
        assert.equal(p.metric,metric,q);
        assert.equal(p.dimension,dimension,q);
        assert.equal(p.filters[0],filter || undefined,q);
        assert.equal(p.sort,sort,q);
        assert.equal(p.limit,limit,q);
        assert.equal(p.share,share,q);
        const actual = db.prepare(sql).all();
        assert.equal(rows.length,actual.length,q);
        rows.forEach(({group,value},i) => {
          if (dimension) assert.equal(actual[i][dimension.name],group,q);
          assert.equal(actual[i][metric.name],value,q);
          if (share) assert.ok(Math.abs(actual[i][metric.name+"_share"] - value/total) < 1e-12,q);
        });
      }
    }
  } finally {
    db.close();
  }
});
