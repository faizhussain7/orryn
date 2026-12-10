# Security Policy

## Reporting a vulnerability

Please **do not** open a public issue for a security problem.

Report it privately through GitHub: **Security → Report a vulnerability** on this
repository. Include the affected version, platform, steps to reproduce and the
impact you expect.

You can expect an acknowledgement within 7 days. Please allow up to 90 days for a
fix before public disclosure.

## Supported versions

Only the latest release on `main` receives security fixes.

## How Orryn handles data

- Chats and memories are encrypted at rest with ChaCha20-Poly1305.
- The vault key is protected by Android Keystore, macOS Keychain or Windows
  Credential Manager.
- Inference runs on the device. Network access is used to browse and download
  models from Hugging Face, to show their details and maker logos (cached on the
  device), and for web lookups and Wikipedia pictures that you switch on.
- Replies that include web results or an attached file run without device tools,
  so text from outside cannot trigger actions.
- Downloaded model files are checked against their published SHA-256.

Encryption at rest does not protect data from malware running as your user, or
from someone with an unlocked device.
