# Web client

The phone as a remote, in a browser. The agent serves it.

```sh
npm install
npm run check   # types, generated from docs/protocol.schema.json
npm test
npm run build   # dist, which is committed
npm run e2e     # against dist; once: npx playwright-core install chromium firefox
npm run agent   # serves dist with a stand-in agent, prints the address
node test/e2e/pictures.ts   # every screen, in test/output
npm run readme  # the pictures of the documentation, in docs/images; again when the look changes
```

Preact renders the screens, because lists and forms keep changing while the
connection comes and goes. Whatever follows a finger goes past it, straight
from the event to the socket. The font is the one of the device.

| Folder | |
|---|---|
| `src/protocol` | message types, pairing and authentication maths |
| `src/link` | one connection, and the session that keeps it alive |
| `src/state` | route, settings, texts in English and Czech |
| `src/pointer` | gestures and the touchpad |
| `src/ui`, `src/screens` | what is seen |
| `test/agent` | a stand-in agent that checks signatures and records requests |
