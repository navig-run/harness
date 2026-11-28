# Test fixtures

## `selfsigned.pfx` + `https_selfsigned.mjs`

A **throwaway** self-signed certificate and the HTTPS server that serves it, used by
`probe::tests::a_self_signed_certificate_is_reported_as_a_tls_error` to prove that a certificate
this machine cannot verify is classified as `HealthState::TlsError` — not as "online" and not as a
generic failure.

- Certificate: `New-SelfSignedCertificate -DnsName 127.0.0.1,localhost` on 2026-11-28, PFX exported
  with the passphrase `navig-harness-test`, and the certificate **deleted from the Windows
  certificate store immediately afterwards**. It authenticates nothing and grants no access; it
  exists only so a client that validates TLS has something to reject.
- The server answers `200` with a body containing `__dsh_boot__`, so the probe would classify it as
  `connected` if TLS were ignored. Only the certificate can make the test fail.
- If the fixture ever needs regenerating, repeat the two steps above (export to `selfsigned.pfx`,
  delete the certificate) and keep the same passphrase, then re-run the test.

No other test reads these files, and the release build does not include them (`src-tauri/tests/` is
not part of the app bundle).
