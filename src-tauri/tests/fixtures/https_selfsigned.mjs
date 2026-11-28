// Minimal HTTPS server with a self-signed certificate, used by the Rust test that
// proves probe::classify_error reports a TLS failure instead of "offline" or "timeout".
//
// It answers every request with the same body the real DSH web app sends when it is
// authenticated, so only the certificate can make the probe fail.
import { readFileSync } from 'node:fs';
import { createServer } from 'node:https';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const pfx = readFileSync(join(here, 'selfsigned.pfx'));

const server = createServer({ pfx, passphrase: 'navig-harness-test' }, (req, res) => {
  res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' });
  res.end('<!doctype html><title>dsh web</title><script>window.__dsh_boot__={}</script>');
});

server.listen(0, '127.0.0.1', () => {
  // The test parses this line to learn the port the OS picked.
  console.log(`listening ${server.address().port}`);
});

for (const signal of ['SIGINT', 'SIGTERM']) {
  process.on(signal, () => server.close(() => process.exit(0)));
}
