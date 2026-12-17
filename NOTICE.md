# Kumo app — Attribution Notice

Kumo app is a Minecraft launcher built on top of **Modrinth App** and
incorporates code and ideas from several open-source projects. This file lists
all upstream sources and their licenses.

## Primary codebase

### Modrinth App

- Source: <https://github.com/modrinth/code> (`apps/app`, `apps/app-frontend`,
  and shared `packages/`)
- Copyright: Modrinth and contributors
- License: **GNU General Public License v3.0 (GPL-3.0)**
- Kumo app is a derivative work of Modrinth App and is distributed under the
  same GPL-3.0 license (see `LICENSE`).

## Additional sources

### Millida Launcher (Мілліда Лаунчер)

- Authored modules for **friend chat**, **co-op invites**, and related
  **user features** were ported from Millida Launcher into Kumo app.
- Used in accordance with the original project's license terms.

### Horizon

- Ideas and support/import code for **Horizon modpacks** are used in Kumo app
  in accordance with Horizon's open-source license.

### bore (`bore-cli`)

- Source: <https://github.com/ekzhang/bore>
- License: **MIT License**
- Used for built-in network tunneling that exposes local worlds to the
  internet via the public `bore.pub` relay.

## License summary

| Component        | License      |
| ---------------- | ------------ |
| Kumo app overall | GPL-3.0      |
| Modrinth App     | GPL-3.0      |
| Millida Launcher | See upstream |
| Horizon          | See upstream |
| bore             | MIT          |
