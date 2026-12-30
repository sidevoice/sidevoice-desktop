// What keeps a request of the page's from leaving in the clear when the code that should have used the app's own way out
// did not: the page's security policy in both apps, and each phone's own rule. A release is blocked by these.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");
const OWN = ["'self'", "tauri:", "http://tauri.localhost", "ipc:", "http://ipc.localhost", "data:", "blob:"];

/** Where the page of `app` may connect, by its policy. */
function connects(app) {
  const { csp } = JSON.parse(read(`${app}/tauri/tauri.conf.json`)).app.security;
  const [directive, ...sources] = csp.split(" ");
  assert.equal(directive, "connect-src", "the one directive, and connections are what it is about");
  return sources;
}

test("the desktop's page connects to the app and to this computer, and to nothing else", () => {
  assert.deepEqual(connects("desktop"), [...OWN, "http://127.0.0.1:*", "http://localhost:*"]);
});

test("the phone's page connects to the app and to nothing else: no machine is on the phone", () => {
  assert.deepEqual(connects("mobile"), OWN);
});

test("Android refuses plain http but to the app's own page", () => {
  const xml = read("mobile/tauri/plugin/android/src/main/res/xml/network_security_config.xml");
  assert.match(xml, /<base-config cleartextTrafficPermitted="false" \/>/);
  assert.deepEqual([...xml.matchAll(/<domain includeSubdomains="false">([^<]+)</g)].map(([, name]) => name),
    ["tauri.localhost", "ipc.localhost"]);
  assert.equal((xml.match(/<domain /g) ?? []).length, 2);
});

test("iOS makes no exception to App Transport Security", () => {
  assert.doesNotMatch(read("mobile/tauri/Info.ios.plist"), /NSAppTransportSecurity|NSAllows/);
});
