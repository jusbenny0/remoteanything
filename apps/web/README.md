# Web client

The phone as a remote, in a browser. The agent serves it.

```sh
npm install
npm run check   # types, generated from docs/protocol.schema.json
npm test
```

| Folder | |
|---|---|
| `src/protocol` | message types, pairing and authentication maths |
| `src/link` | one connection, and the session that keeps it alive |
| `test/agent` | a stand-in agent that checks signatures and records requests |
