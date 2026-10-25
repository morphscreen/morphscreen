# morphscreen-media

Photos for answers, found on the app's own Pexels, Unsplash or Openverse
key. The model asks for a photo by describing it
(`![Belém Tower on the Tagus](find)`); as the answer streams, msapi searches
the app's provider, picks a photo that matches well enough and points the
image at the provider's own address, with its credit as the title. We never
fetch, keep or serve the photo itself. docs/media.md has the rules.

This is a library msapi uses; there's no service of its own (the old
media.morphscreen.com proxy was shut down 2026-10-26).
`MORPHSCREEN_MEDIA_CACHE` is where what each search found is kept, by the
key's hash. Openverse is kept to public domain, CC0, CC BY and CC BY-SA
photos, and no provider's photos are used for people.
