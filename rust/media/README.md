# msmedia

Photos for answers, from our own host. The model asks for a
photo by describing it (`![Belém Tower on the Tagus](find)`); before the
answer reaches the app, this finds a licensed photo on Wikimedia Commons or
Openverse and points the image at our proxy, with its credit as the title.
A reader's browser or phone only ever talks to us. docs/media.md has the
rules.

msapi serves the same routes; this runs them on their own:

```sh
cargo run -p morphscreen-media -- serve --addr 127.0.0.1:8790 --origin https://api.example.com
cargo run -p morphscreen-media -- find "Belém Tower"       # the photo a request gets, as JSON
cargo run -p morphscreen-media -- rewrite --out DIR FILE   # fill the photo requests in saved answers
```

`MORPHSCREEN_MEDIA_KEY` signs media URLs, so the proxy fetches only what
was resolved; `MORPHSCREEN_MEDIA_CACHE` and `MORPHSCREEN_MEDIA_CACHE_MAX`
are where photos are kept and how much (2 GB). Map tiles load from the app's
own provider, never through us (docs/media.md). Only public domain, CC0, CC BY and CC BY-SA
photos are used, and never of people.
