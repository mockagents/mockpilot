const test = require("node:test");
const assert = require("node:assert/strict");
const http = require("node:http");
const fixture = require("../../../fixtures/admin-contract.json");
const { MockPilotClient } = require("../dist/MockPilotContainer");

async function fakeAdmin(t) {
  const requests = [];
  const server = http.createServer(async (req, res) => {
    const chunks = [];
    for await (const chunk of req) chunks.push(chunk);
    requests.push({ path: req.url, body: JSON.parse(Buffer.concat(chunks).toString() || "{}"), key: req.headers["x-api-key"] });
    res.writeHead(201, { "Content-Type": "application/json" });
    res.end('{"id":"example"}');
  });
  await new Promise(resolve => server.listen(0, "127.0.0.1", resolve));
  t.after(() => new Promise(resolve => server.close(resolve)));
  return { client: new MockPilotClient(`http://127.0.0.1:${server.address().port}`, "test-key"), requests };
}

test("native and convenience input becomes the canonical wire contract", async t => {
  const { client, requests } = await fakeAdmin(t);
  await client.stubFor(fixture.createStub);
  const sent = requests.at(-1).body;
  delete sent.id;
  assert.deepEqual(sent, fixture.createStub);
  assert.equal(fixture.createStub.id, undefined);
  await client.batchCreateStubs([{ request: { method: "POST", urlPath: "/legacy", headers: { "X-Test": { equalTo: "yes" } }, queryParameters: { q: { contains: "value" } }, bodyPatterns: [{ equalToJson: '{"ok":true}' }] }, response: { status: 201, body: "created", headers: { "X-Test": "yes" }, fixedDelayMilliseconds: 5 }, scenarioName: "flow", requiredScenarioState: "Started", newScenarioState: "Done" }]);
  const stub = requests.at(-1).body.stubs[0];
  assert.deepEqual(stub.request.url, { type: "UrlPath", value: "/legacy" });
  assert.deepEqual(stub.request.queryParams.q, { type: "Contains", value: "value" });
  assert.deepEqual(stub.request.bodyPatterns[0].value.json, { ok: true });
  assert.deepEqual(stub.response.body, { type: "Literal", value: "created" });
  assert.deepEqual(stub.response.headers["X-Test"], ["yes"]);
  assert.deepEqual(stub.response.delay, { type: "Fixed", milliseconds: 5 });
  assert.deepEqual(stub.scenario, { name: "flow", requiredState: "Started", newState: "Done" });
  await client.batchDeleteStubs(["example"]);
  assert.deepEqual(requests.at(-1).body, { ids: ["example"] });
  for (const spec of [fixture.openApiImport.spec, "openapi: '3.0.0'"]) {
    await client.importOpenApi(spec);
    assert.deepEqual(requests.at(-1).body, { spec });
  }
  assert(requests.every(request => request.key === "test-key"));
  await assert.rejects(client.stubFor({request: {urlPath: "/a", urlPattern: ".*"}, response: {}}), /only one URL/);
  await assert.rejects(client.stubFor({request: {headers: {"X-Test": {type: "Present", equalTo: "yes"}}}, response: {}}), /native and convenience/);
});

test("service conformance on explicitly supplied disposable URLs", {skip: !(process.env.MOCKPILOT_ADMIN_URL && process.env.MOCKPILOT_MOCK_URL)}, async () => {
  const client = new MockPilotClient(process.env.MOCKPILOT_ADMIN_URL, process.env.MOCKPILOT_API_KEY);
  const url = process.env.MOCKPILOT_MOCK_URL.replace(/\/$/, "");
  await client.reset();
  try {
    const id = await client.stubFor(fixture.createStub);
    let response = await fetch(url + "/api/hello");
    assert.equal(response.status, 200);
    assert.deepEqual(await response.json(), { message: "hello" });
    assert.equal((await client.getStub(id)).id, id);
    const batch = await client.batchCreateStubs(fixture.batchCreate.stubs);
    const ids = batch.stubs.map(stub => stub.id);
    assert.equal(ids.length, 2);
    assert.equal((await fetch(url + "/second")).status, 201);
    await client.batchDeleteStubs(ids);
    assert.equal((await fetch(url + "/second")).status, 404);
    await client.importOpenApi(fixture.openApiImport.spec);
    assert.equal((await fetch(url + "/imported")).status, 200);
    assert((await client.getJournalCount()).count >= 4);
    await client.deleteStub(id);
    assert.equal((await fetch(url + "/api/hello")).status, 404);
  } finally { await client.reset(); }
});
