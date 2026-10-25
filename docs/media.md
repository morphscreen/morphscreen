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

### The app's own pictures

An app with pictures of its own (a shop's products, a listing's rooms)
gives them with the request, and the model shows them by id:

```json
"morphscreen": {
  "images": [
    { "id": "3", "url": "https://cdn.shop.example/mugs/blue.jpg", "alt": "Blue mug", "credit": "Photo: [Shop](https://shop.example)" }
  ]
}
```

The model is told each id and its `alt` (never the address, which it would
mangle, and which costs more tokens than an id) and writes
`![The blue one](img:3)`. The API puts the URL in, with the credit as its
title when there is one, and the picture's host is allowed with it. An id
it doesn't have shows as its description. Up to 200 a request.

### The app's own photo key

With `photos` set to the app's own key for Pexels, Unsplash or Openverse,
its photo requests are searched on Commons first, as always, then on that
provider in place of our Openverse, on the app's quota:

```json
"photos": { "pexels": "<key>" }
"photos": { "unsplash": { "key": "<access key>", "app": "<your app's name on Unsplash>" } }
"photos": { "openverse": { "client_id": "...", "client_secret": "..." } }
"photos": false
```

`false` turns the searches off: requests stay `find`. A key is used for the
request and never kept. Pexels' photos come through our proxy like the
rest. Unsplash's terms ask that its photos load from Unsplash itself, that
each use be counted, and that the credit link the photographer and
Unsplash with the app's name; the API does all three, and allows
images.unsplash.com in its HTML. An app that renders the text itself adds
`images.unsplash.com` to its SDK's `imageHosts`. What Commons or our
Openverse found serves every app; what an app's key found is kept for that
key alone.

### Within each source's rules

Every call goes out through its source's gate (rust/media/src/pace.rs):

- Wikimedia's API (Commons and Wikidata together): one call at a time and
  under five a second, or three at a time and ten a second with a Wikimedia
  login (`MORPHSCREEN_WIKIMEDIA_TOKEN`, an OAuth 2 owner-only token); after a
  call slower than a second, five seconds before that slot's next.
- upload.wikimedia.org: two downloads at a time, 25 Mbps at most.
- Openverse: 20 searches a minute and 200 a day anonymous, 100 and 10,000
  with our registered client.
- An app's own key: a few at a time, stopping when its provider's
  rate-limit headers say nothing is left.

A 429 or 503 pauses that source for its Retry-After. A search that would
wait behind too many others, or past a day's limit, is refused at once: the
request stays `find`, nothing is kept, and the next answer that asks tries
again. A request's subject (its first two words) is searched on Commons
only when the whole request found nothing convincing. When a photo is
picked, its file is fetched at the widths readers ask for (1280, 960 and
500), so the readers who open the answer next only hit our cache; two
readers asking for one file at once fetch it once.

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
The map under the pins comes from the app's own map provider, on its own
key, straight from the provider (roadmap Q15; none of their terms allow
caching their tiles through someone else's server, so we don't):

```ts
// web
createAnswer(el, { core, maps: { provider: "stadia", key: "..." } });
{ provider: "google", key: "...", language: "en-GB", region: "GB" }  // Google's Map Tiles API
{ provider: "maptiler", key: "..." }
{ provider: "thunderforest", key: "..." }
{ provider: "tiles", url: "https://tiles.example/{z}/{x}/{y}.png", credit: "© ..." }  // any tile server
```

```kotlin
// Compose
AnswerView(answer, maps = MapTiles.Stadia(key = "..."))
```

Each provider's credit shows under the map, as its terms ask: Google's is
"Google Maps" and the copyright line its viewport call gives for what the
map shows. In dark mode Stadia, MapTiler and Thunderforest draw their own
dark style (pass `style` and `darkStyle` to choose others); nobody's tiles
are recoloured, since their terms don't allow it. Google's 2D tiles are
billed to the app's Google Cloud account (100,000 free a month, then $0.60
per 1,000 when we checked, 2026-10-25; a map is about 9 tiles); the others
count against the app's own plan.

Without a provider a map is its pins on a plain ground, with each place
linking to OpenStreetMap; the live map (MapLibre, which the web SDK takes
as `maplibre`) needs a provider too. On Android the map is MapLibre on the
same providers; on iOS it's MapKit's, with Apple's tiles. A page with a
content security policy lets the provider's host load images (and, for
Google, `connect-src https://tile.googleapis.com` for its session).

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
- `GET /v1/media/health`: `ok`.

Files are fetched once and kept on disk, within bounds: photos unused for 60
days and lookups past their keep are dropped, then
the least recently used photos until they fit `MORPHSCREEN_MEDIA_CACHE_MAX`
(2 GB). Only images (checked by their first bytes) are passed on, and every
reader's address is rate limited (behind Caddy, set `MORPHSCREEN_TRUST_PROXY=1`).
Environment: `MORPHSCREEN_MEDIA_KEY` (base64url, 32 bytes or more; made once in
`~/.config/morphscreen/media.key` if unset), `MORPHSCREEN_MEDIA_CACHE`,
`MORPHSCREEN_MEDIA_CACHE_MAX`,
`OPENVERSE_CLIENT_ID` and `OPENVERSE_CLIENT_SECRET` (a registered Openverse
client; its token is fetched and renewed by itself), `MORPHSCREEN_WIKIMEDIA_TOKEN`
(a Wikimedia OAuth 2 owner-only token: three calls at a time instead of one).

It runs at https://media.morphscreen.com: a static binary
(`cargo zigbuild --release -p morphscreen-media --target x86_64-unknown-linux-musl`)
as `morphscreen-media.service` on the VPS, a hardened systemd unit with a
dynamic user, behind Caddy. Its key is in `/etc/morphscreen/media.env`; the API
(Phase G) runs the resolver in the same process with the same key, and
until then `msmedia rewrite` on the box (as the service's user) fills
answers for demos.

Still to set before real traffic: our Openverse client and a Wikimedia
login, both registered to support@morphscreen.com (until then Openverse
allows 200 searches a day, Wikimedia one call at a time).
