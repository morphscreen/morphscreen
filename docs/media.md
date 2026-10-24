# Photos, icons and maps

Answers can show real photos, icons and maps. None of it loads from a host
the app didn't choose.

## Photos

The model asks for a photo of a real place, dish, animal, plant or artwork
by describing it:

```markdown
![Belém Tower on the Tagus](find)
```

Before the answer reaches the app, the media service finds a licensed photo
for it on Wikimedia Commons (or Openverse, for everyday things) and rewrites
the image to our proxy, with the credit as its title:

```markdown
![Belém Tower on the Tagus](https://api.example.com/v1/media/images/<token> "[Felipegtx](https://commons.wikimedia.org/wiki/File:...), [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/), via Wikimedia Commons")
```

Every renderer shows the credit under the photo. Some requests get no photo
on purpose, and keep `find`, which renderers show as the description in a
tile:

- people, and names that read like a person's (Wikidata decides: a tower or
  a plant is fine, a person or a name it doesn't know is not);
- the answer's own made-up things: an app's dashboard, a portfolio's
  projects, "Customer 9";
- anything no candidate matches well enough. A wrong photo is worse than
  none.

Licenses: public domain, CC0, CC BY and CC BY-SA only (nothing
non-commercial or no-derivatives). Photos with personality-rights or
trademark restrictions on Commons are skipped.

### Through the API, as the answer streams

The API fills an answer's requests as it streams (rust/api/src/photos.rs).
Text goes on as it comes, except from a request's `![` to the end of its
line: each search starts the moment its `)` arrives, the model is read on
while the line waits, and the line goes on with the photos found by then,
at most 3 seconds after it ends (`MORPHSCREEN_PHOTO_WAIT`). A search that
takes longer leaves its request as `find` and runs on, so the next answer
that asks gets the photo from the cache at once. On ten real requests with
an empty cache (2026-10-25), searches took 1.3 to 9.6 seconds, half under
1.8; four took over 3. A recorded answer (`replay/...`) is filled the same
way, and so is a whole answer (`stream` false) before it's sent.

## Where images may load from

Each SDK loads images only from the API's media origin and the hosts the app
lists. Any other address, including a URL the model wrote, never loads: it
shows its description (an avatar its initials). Loading it would tell that
host who is reading, and a URL can carry what the page holds out to anyone.

```ts
// web
createAnswer(el, { core, media: "https://api.example.com", imageHosts: ["cdn.shop.example"] });
<Answer core={core} media="https://api.example.com" imageHosts={["cdn.shop.example"]} />
```

```swift
// SwiftUI
AnswerView(answer, media: MediaPolicy(origin: URL(string: "https://api.example.com"), hosts: ["cdn.shop.example"]))
```

```kotlin
// Compose
AnswerView(answer, media = MediaPolicy(origin = "https://api.example.com", hosts = listOf("cdn.shop.example")))
```

On Compose the SDK loads allowed images itself; an app that passes its own
loader (Coil, say) still only gets the URLs the policy allows.

The core's HTML (a page rendered on a server, or `mscore html`) follows the
same rule: with no hosts set only data: images load, and a picture from
anywhere else shows what it stood for, as the SDKs draw it (a tile with its
description, an avatar's initials, a picture's outline beside a product, a
video without its poster). The web SDK hands its media origin and hosts to
the core, so the page and the core's HTML match.

```
mscore html answer.md --media https://api.example.com --image-hosts cdn.shop.example
session.allowImages(origin: URL(string: "https://api.example.com"), hosts: ["cdn.shop.example"])   // Swift
session.allowImages("https://api.example.com", listOf("cdn.shop.example"))                          // Kotlin
ms_parser_allow_images(p, "https://api.example.com", "cdn.shop.example");                          // C
```

## Icons

Stat and Button take an `icon`: a Phosphor name (229 of the regular weight).
The core accepts the names models write from other sets too (`location`,
`MapPin`, `settings-outline`, `trending_up`) and sends the path with the
node, so the SDKs draw it without an icon font or a table of their own. An
unknown name, or an icon on a component that takes none, shows nothing and
never fails the answer.

## Maps

The core draws a Map's places in Web Mercator at the zoom that fits them.
With a media origin, the web SDK lays OpenStreetMap tiles from our proxy
under the pins, with OpenStreetMap's credit; MapLibre (on the web when the
app passes it, and Android's built-in map) reads its tiles through the
proxy too. On iOS the map is MapKit's.

## The media service

`rust/media` (`msmedia`) is the service until the API serves it:

```
msmedia serve [--addr 127.0.0.1:8790] [--origin https://api.example.com]
msmedia rewrite --out DIR FILE...        fill the photo requests in answers
msmedia find "Belém Tower"               the photo a request gets, as JSON
```

- `GET /v1/media/images/{token}[?w=330|500|960]`: a photo it resolved. The
  token is the upstream address signed with HMAC-SHA256, so the proxy only
  ever fetches what it found itself, and only from the sources' file hosts.
  Smaller widths come from Commons' and Flickr's own sizes.
- `GET /v1/media/tiles/{z}/{x}/{y}.png`: a map tile.

- `GET /v1/media/health`: `ok`.

Files are fetched once and kept on disk, within bounds: photos unused for 60
days, tiles over a week old and lookups past their keep are dropped, then
the least recently used photos until they fit `MORPHSCREEN_MEDIA_CACHE_MAX`
(2 GB). Only images (checked by their first bytes) are passed on, and every
reader's address is rate limited (behind Caddy, set `MORPHSCREEN_TRUST_PROXY=1`).
Environment: `MORPHSCREEN_MEDIA_KEY` (base64url, 32 bytes or more; made once in
`~/.config/morphscreen/media.key` if unset), `MORPHSCREEN_MEDIA_CACHE`,
`MORPHSCREEN_MEDIA_CACHE_MAX`, `MORPHSCREEN_TILES` (the tile server),
`OPENVERSE_CLIENT_ID` and `OPENVERSE_CLIENT_SECRET` (a registered Openverse
client; its token is fetched and renewed by itself).

It runs at https://media.morphscreen.com: a static binary
(`cargo zigbuild --release -p morphscreen-media --target x86_64-unknown-linux-musl`)
as `morphscreen-media.service` on the VPS, a hardened systemd unit with a
dynamic user, behind Caddy. Its key is in `/etc/morphscreen/media.env`; the API
(Phase G) runs the resolver in the same process with the same key, and
until then `msmedia rewrite` on the box (as the service's user) fills
answers for demos.

Still to set before real traffic: Openverse allows 200 searches a day
without credentials, and OpenStreetMap's tile servers don't allow heavy
use by apps. Both need a registered client or another provider (tiles from
a commercial provider or our own); the proxy hides which from the SDKs.
