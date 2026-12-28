import test from 'node:test'
import assert from 'node:assert/strict'
import { build } from 'esbuild'
import { readFile } from 'node:fs/promises'

async function client(dev = false) {
  const result = await build({
    stdin: { contents: "export * from './src/api/client.ts'; export * from './src/api/connection.ts'", resolveDir: process.cwd() },
    bundle: true, format: 'esm', write: false,
    define: { 'import.meta.env.DEV': String(dev) },
  })
  return import(`data:text/javascript;base64,${Buffer.from(result.outputFiles[0].text + `\n// ${Math.random()}`).toString('base64')}`)
}
function browser(origin = 'https://localhost:9443') {
  const storage = new Map()
  globalThis.window = Object.assign(new EventTarget(), {
    location: { origin },
    sessionStorage: { getItem: k => storage.get(k), setItem: (k,v) => storage.set(k,v), removeItem: k => storage.delete(k) },
  })
  return storage
}

test('production uses custom same-origin ports and tab-scoped header authentication', async () => {
  const storage = browser()
  const api = await client()
  const notifications = []
  window.addEventListener(api.AUTH_CHANGED, event => notifications.push(event))
  api.setApiKey('fixture-secret')
  assert.equal(storage.get('mockpilot.adminApiKey'), 'fixture-secret')
  assert.equal(api.eventSocketUrl(), 'wss://localhost:9443/ws?client=browser-v1')
  assert.equal(notifications[0].detail, undefined)
  globalThis.fetch = async (url, options) => {
    assert.equal(url, '/stubs')
    assert.equal(options.headers.get('X-API-Key'), 'fixture-secret')
    assert.ok(!url.includes('fixture-secret'))
    return new Response(JSON.stringify({stubs:[],total:0}), { status:200 })
  }
  assert.equal((await api.listStubs()).total, 0)
  api.setApiKey('')
  assert.equal(storage.size, 0)
})

test('dev API and WebSocket share the Vite proxy origin', async () => {
  browser('http://localhost:3000')
  const api = await client(true)
  assert.equal(api.apiPath('/stubs'), '/api/stubs')
  assert.equal(api.eventSocketUrl(), 'ws://localhost:3000/api/ws?client=browser-v1')
})

test('unauthorized errors trigger login without exposing echoed response or key', async () => {
  browser()
  const api = await client()
  api.setApiKey('fixture-secret')
  let notified = false
  window.addEventListener(api.AUTH_REQUIRED, () => { notified = true })
  globalThis.fetch = async () => new Response('echoed fixture-secret', {status:401})
  await assert.rejects(api.listStubs(), error => !error.message.includes('fixture-secret') && error.message.includes('API key'))
  assert.ok(notified)
})

test('OpenAPI wire response is normalized and reset accepts an empty successful body', async () => {
  browser()
  const api = await client()
  globalThis.fetch = async (url, options) => {
    if (url === '/openapi/import') {
      assert.deepEqual(JSON.parse(options.body), {spec:'openapi: 3.0.0'})
      return new Response(JSON.stringify({stubs_created:2,stubs:[{id:'one'},{id:'two'}]}), {status:201})
    }
    assert.equal(url, '/reset?confirm=true')
    return new Response('', {status:200})
  }
  assert.equal((await api.importOpenApi('openapi: 3.0.0')).stubsCreated, 2)
  await api.resetAll()
})

test('production build references real assets beneath the mounted UI path', async () => {
  const html = await readFile('dist/index.html', 'utf8')
  const assets = [...html.matchAll(/(?:src|href)="(\/__admin\/ui\/assets\/[^"?#]+)"/g)].map(match => match[1])
  assert.ok(assets.some(path => path.endsWith('.js')))
  assert.ok(assets.some(path => path.endsWith('.css')))
  for (const path of assets) assert.ok((await readFile(`dist/${path.slice('/__admin/ui/'.length)}`)).length > 0)
})

test('all packaged UI deep links render their page beneath the mount prefix', async () => {
  browser()
  const result = await build({
    stdin: { contents: `
      import {createElement} from 'react';
      import {renderToString} from 'react-dom/server';
      import {MemoryRouter} from 'react-router-dom';
      import App from './src/App.tsx';
      export function render(path) {
        return renderToString(createElement(MemoryRouter, {basename:'/__admin/ui', initialEntries:[path]}, createElement(App)));
      }`, resolveDir: process.cwd() },
    bundle:true, format:'cjs', platform:'node', write:false,
    define: {'import.meta.env.DEV':'false', 'import.meta.env.BASE_URL':'"/__admin/ui/"', 'process.env.NODE_ENV':'"production"'},
  })
  const {createRequire} = await import('node:module')
  const require = createRequire(import.meta.url)
  const module = {exports:{}}
  new Function('require','module','exports',result.outputFiles[0].text)(require,module,module.exports)
  for (const [path,title] of [['','Dashboard'],['/','Dashboard'],['/stubs','New Stub'],['/journal','Request Journal'],['/callbacks','Incoming requests'],['/errors','Unmatched requests'],['/reports','Download CSV'],['/import','Import OpenAPI Spec'],['/settings','Server Information']]) {
    assert.ok(module.exports.render(`/__admin/ui${path}`).includes(title), path)
  }
})
