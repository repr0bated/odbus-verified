# Container chat payload staging

`stage-chat-payload.sh` installs a prebuilt `chat-route` ELF and browser
`dist/` into an offline container snapshot root. It does not compile, start
services, or edit grants.

```sh
cargo build --release -p op-chat-interface --bin chat-route
# from 3tched.com GUI repo, after npm run build:
sh deploy/container/stage-chat-payload.sh SNAPSHOT_ROOT \
  target/release/chat-route /path/to/3tched.com/dist
```

Host Golden stages the dashboard and `op-chat-responder`. When the release
tree also contains a built `chat-route`, `17-finalize-golden-runtime.sh`
installs it. This script remains the offline snapshot path. See
`.kiro/specs/identity-chat-interface/records/sealed-surfaces-ownership.md`.
