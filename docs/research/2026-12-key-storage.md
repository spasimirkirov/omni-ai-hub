# Where the keys are kept: results of the trial

Date: 2026-12-28 · `keyring` 4.2.0 with default settings · `set` and `get` in separate processes, with `ünïcode`

| System | Result |
|---|---|
| Windows 11 | Works. At most 1280 characters (2560 bytes in UTF-16), then `TooLong` |
| Ubuntu 24.04, unlocked `gnome-keyring` | Works. Tried with up to 20,000 characters |
| Ubuntu 24.04 without D-Bus | `Entry::new` returns `NoDefaultStore` |
| Ubuntu 24.04 with D-Bus, without Secret Service | `Entry::new` returns `NoDefaultStore` |
| macOS | **Not checked**, no machine available |

## Choice

- **Windows:** our `wincred` code stays. It also reads the old entries, and the library adds nothing for us.
- **Linux and macOS:** `keyring` 4.x. macOS is to be confirmed on a real machine before the beta.
- The limit of 1200 characters (`MAX_KEY_CHARS`) stays the same for all systems.
- `NoDefaultStore` is shown as an explanation: there is no key store, install and unlock GNOME Keyring
  or KWallet. Nothing is silently written to a file.

## Still to check

- KWallet under KDE, and a locked `gnome-keyring` (whether a password window appears).
- Whether macOS Keychain asks again for every new unsigned version.
