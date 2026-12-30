---
title: How It Connects
description: Independent Spotify grants, what is stored, and how API traffic is routed.
nav_order: 1
---

## Independent grants, once each

After sign-in, the one-time player setup leads with [Spotify Soloist](/soloist/)
on supported platforms. This also appears for existing built-in listeners
after updating. Its personal key and pairing are separate from the grants
below. Choosing the built-in player is remembered; existing librespot grants
remain available for playback and library requests.

Spotifast uses separate credentials for Web API access and local playback:

1. **Your registration**, the Client ID you get by registering Spotifast with
   Spotify (the personal app below), carries the Web API: account,
   library, catalogue, search, playlists and playback control. Since 0.14.2
   it is the only way to sign in. The sign-in screen walks through
   registering, and the Client ID is kept in settings
   ([Getting Started](/getting-started/#make-a-spotify-app)). Before
   opening the browser, Spotifast asks Spotify's token endpoint whether it
   knows the Client ID, with a code that cannot be valid: an unknown client
   is refused as such, a real one for the code, and the sign-in screen says
   which. Spotify's own page shows a redirect URI that does not match and
   never tells the app, so the screen waiting for the browser explains it.
   Home's **Made for you** shelf first reads the account's actual
   personalized section over the playback session. Only if that read fails
   does it try four playlist searches as an approximate fallback.
2. **A shared grant from before 0.14.2.** Earlier versions signed everyone in
   through one app, which the ncspot project registered. It stopped taking
   new sign-ins in October 2026
   ([#1057](https://github.com/crmne/spotifast/issues/1057)), and Spotifast
   no longer carries its Client ID. A grant already saved for it keeps
   working: it is stored with the ID it was issued to and refreshes with
   that. Complete playlist-library views and the playlist half of a search
   stay on it while it lasts, so Spotify-owned results are not filtered out.
   When Spotify refuses it, a personal app carries on alone; without one,
   the sign-in screen says why and shows the setup. Both Web API grants
   must verify as the same Spotify account. Spotify's desktop client
   identity cannot take its place: Spotify answers its Web API requests
   with "too many requests" from the first one.
3. **Local playback** uses
   [librespot](https://github.com/librespot-org/librespot). It needs one more
   browser approval and keeps an independent reusable credential. Spotify Premium
   is required. While it is signed in, its session also reads the playlists
   a personal app cannot: other people's, Spotify's own among them, and the
   account's own when there is no personal app. A playlist opened before the
   session is up, such as Discover Weekly right after starting, goes to the
   Web API; if that fails, what failed is read again over the session once it
   connects. The personalized Made for you
   shelf needs this active session and a verified Web API grant, preferably
   personal. Spotify's private Home request receives the Web API access token as
   its `sp_t` context and the session's Login5 bearer and client token as
   headers. No token is logged
   or persisted for this shelf. Its response is kept in memory for ten minutes
   per account. Visible cards are also saved in the account-scoped Home cache
   for the next start and removed on sign-out. A manual refresh bypasses the
   in-memory cache but respects any
   `Retry-After` cooldown. A failed refresh keeps previously shown cards.
   If the Home read fails or playback is not set up, a Web API search looks for
   Spotify-owned playlists named Discover Weekly, Release Radar, Daily Mix,
   and daylist. The shelf keeps its **Made for you** heading, although search
   cannot recover the account's Home ordering or every personalized card.
   The same read also asks for the account's **Your top mixes** section, at
   the same time, with the same tokens, cache and cooldown; a `Retry-After`
   from either section pauses both. Search cannot find personal mixes, so
   that shelf has no fallback and keeps any cards it already shows.
   When playback becomes ready after Home, the personalized read is retried
   while existing cards stay visible. Shared rate limits can still prevent
   this fallback from loading. This
   private response can change without notice. Radio pages come only from
   this session: the Web API has no stations. Opening one resolves the
   station and reads its songs' details in one batched request. With
   Autoplay on, a single song played on another device, which would stop
   after it, waits up to two seconds for its station the same way, and plays
   first with the station's songs after it; a station that fails or is late
   leaves the song to play alone. Soloist gets the station too: Spotify's
   Autoplay there picks songs only once the lone song ends, so the queue
   would show nothing coming until then. A single on Soloist, one song or
   several versions of one, goes the same way: all its songs from the one
   chosen, then that song's station. With Shuffle on, a single of several
   songs plays as itself, since its songs would mix with the station's.
   Play counts on album pages and an artist's popular songs come from the
   same Pathfinder queries Spotify's own album and artist pages make, with the
   session's token and an already verified Web API grant. Albums are read once
   per run; artist overviews are revalidated after ten minutes while viewed. A
   failed first read leaves the column out; an artist refresh keeps previously
   received counts visible. The artist query also carries the monthly listeners
   shown on the artist page and in the Info tab, and the biography the Info
   tab shows as plain text, without its links. The album query also says which of its songs this
   account cannot play, and the album page greys them out: the Web API's album
   songs, asked for without a market, never say.

   Opening a profile reads Spotify's profile view and up to 50 public playlists
   over the same account's playback session. When the profile permits it, the
   session also asks for its public followers and following. The signed-in
   listener's monthly top artists and tracks use the Web API's short-term
   ranking. Without playback access, the listener's profile uses the Web API
   account details and public playlists owned by that account. On another
   person's profile, the Web API library says whether the listener follows
   them, and the Follow button writes to it.

   The **Listening activity** panel also needs this session. While the panel
   is open, and only then, the session reads Spotify's private
   `listening-activity/v1/feed` every 15 seconds through librespot's
   spclient, then reads the songs' details in one batched request. Friends' names, avatars and playlist names
   are read once per run and kept in memory. Nothing from the panel is written
   to disk or logged. If the feed fails, the session's older
   `presence-view/v1/buddylist` stands in.

   A changed Soloist audio quality or volume normalization is stored through
   this session too, with one request to Spotify's private
   `PlaybackSettingsService` naming Spotifast's own Soloist device
   ([details](/soloist/#playback-and-current-limits)).

When Soloist plays, **Settings → Spotify Soloist → Spotify access** keeps this separate
connection available. **Authorize** opens the existing browser approval without
switching playback to the built-in player. Once connected, missing Made for you,
listening activity and lyrics can be read again through the session.

Local playback authorization stays separate from the Web API grants. Its
browser approval requests only the streaming permission and always shows the
consent dialog. The playback session uses the account ID verified by a
Web API grant, so it cannot sign in without one: there is no playback-only
mode. A verified personal app can complete sign-in while a shared grant's
verification is still waiting. That verification keeps retrying in the
background through rate limits without showing the top bar's "Waiting for
Spotify" spinner, since nothing on screen waits for it. A request waiting for
shared access that turns out not to exist goes to the personal app.

Web API sign-in opens the browser only after its local callback port is available. If
port 8989 is occupied, the sign-in screen keeps the error visible. Close the
app using that port, then choose **Try again**. Since 0.13.2, playback setup
does the same with its port, 8898: if another app holds it, Settings shows the
error, the browser stays closed, and a saved playback approval is kept.

Artist pages read popular tracks over the verified account's local playback
session when it is ready. The list uses that account's country, or Spotify's
worldwide (`ZZ`) ranking when its country is absent, and keeps the first ten
tracks in Spotify's order. Track details arrive in one metadata batch. If the
session is unavailable or cannot answer, the Web API remains the fallback,
including its rate limits. It goes to a shared grant from before 0.14.2
while one is signed in, and otherwise to the personal app, which Spotify may
refuse it. A different account's playback
session never supplies this list.
An explicitly empty ranking is kept. If a nonempty ranking resolves to no
tracks, the Web API gets its turn rather than showing a false empty answer.
If Popular was requested before the session connected and failed, Spotifast
retries it once when that session becomes ready, including a failure arriving
after readiness. Successful lists, including empty ones, are kept. A failed
session-backed retry remains visible rather than starting a retry loop.
Each request carries an identity that survives page recreation and account
reset; an older response cannot retry or replace a newer Popular list.

Related artists also prefer the same-account playback session. The existing
configured HTTP client sends `queryArtistRelated` with the session's Login5
bearer and client token, without waiting on the Web API's authorization,
rate-limit cooldown or request budget. The returned cards retain their order,
names and images. A successful empty list stays empty; a missing or malformed
private response falls back to the Web API, with the same limits as popular
tracks. This uses the
same session-read deadline and does not request another grant or permission.

Background reads have separate four-request budgets for the shared Web API,
the personal Web API, and the playback session. Waiting for shared sign-in or
rate-limit recovery therefore cannot occupy the personal app's or playback
session's slots. A failed session read releases its slot before trying the Web
API. Foreground requests retain their existing transport concurrency limit.

Since 0.8.0, local playback retains the artist IDs
already supplied by librespot. Artist links in the player bar work before the
Web API's track metadata arrives, without an extra request.

Since 0.8.0, local seeks discard audio queued from the previous
position once librespot confirms the seek. This also applies when another
Spotify client controls playback on this computer. Natural track transitions
retain their queue for gapless playback. The seek still waits for librespot to
find and fetch the requested audio, and sound already handed to the device
cannot be recalled. Seeking adds no Web API request or full-track download.

Explicit track replacements and confirmed seeks also clear the equalizer's
filter history and the limiter's eight milliseconds of held audio. This keeps
a fragment of the previous song out of a replacement's silent intro. Natural
track transitions and pause/resume retain that history.

Since 0.8.0, requests that need a grant still being
verified wait for it instead of showing "not signed in". Sign-out cancels
pending requests, and their late results cannot undo a new sign-in. If Spotify
rejects a saved refresh grant, Spotifast removes that grant and asks for a new
browser approval. Upgrading to protected storage does not itself require
signing in again.

Each personal app has its own Development Mode quota; a shared grant shares
its app's quota with everyone still signed in through it. Playback state is
checked every 15
seconds, every 30 while the
window cannot be seen and nothing plays, every 4 while the window is visible
for ten seconds after a command or a switch to another device, once more
just after a song on another device should end, and as soon as this computer's
player stops. While local playback is signed in, Spotify pushes changes on
another device over the session: a switch, play or pause, another song,
shuffle or repeat prompts a check soon after (pushes that arrive close
together, or while a check is under way, share one; a volume change needs
none), so the regular check runs only every 60 seconds as a safety net. The
Home podcast shelf reads its episodes at most once an hour for the same saved
shows, unless you refresh; a read that failed for any show, or a change to the
saved shows, reads them again on the next Home refresh. See
[Make It Even Faster](/make-it-even-faster/#api-rate-limits).

Since 0.8.0, a search runs as two requests when a
personal app is ready and a shared grant is still signed in: songs, artists,
albums, podcasts, and episodes on the personal app, and playlists on the
shared app. This moves catalogue search off the quota Spotify divides among every user
of the shared app. Each half is shown the moment it
arrives, so a shared app waiting out a rate limit no longer holds up the songs,
and playlists appear underneath when that wait ends. A half belonging to an
earlier search is discarded rather than shown beside a newer one. A newer or cleared search cancels the previous requests, including waits
for shared access. If either half fails, the successful results remain usable
with an error for the failed part. A new query starts a fresh result set; old
songs never appear under its name. The loading indicator remains until both
parts finish. A personal app answers
with ten results for each type where the shared app answers with twenty, because
Development Mode rejects the larger page. With only one grant, one request
asks for all six types. A search page filtered to one type asks
for the next page of that type, from the next offset, as it scrolls near the
end, one page at a time and only once both halves have answered, up to
Spotify's last offset of 1000 or a page that adds nothing new; All shows
the first page only. Spotify
answers a null in place of each playlist it withholds from the app, such as
its own playlists from a personal app created since November 2024. Spotifast
drops these, so a page can show fewer playlists than its limit.

Since 0.8.0, verified Premium accounts using a shared grant see a
one-time introduction to their own app. Setup and dismissal are remembered in
settings. The prompt uses the existing account profile and adds no request.
When Spotify answers a shared-app Web API request with "too
many requests" (HTTP 429), those accounts also see a banner offering the same
setup, at most once a day and never again after it was closed three times.
It reads the answer the request already received and adds no request.

Since 0.8.0, explicitly sorting a Library section loads its remaining
pages through the existing Web API grant, one at a time, while loaded entries
stay visible. A failed page stops automatic loading. Spotify custom playlist
order uses the existing account-scoped rootlist from local playback; sorting
and dragging never write that order back to Spotify. When the window regains
focus, or is shown again from the tray, after every playlist page has loaded,
Spotifast reads the rootlist again over the playback session, at most once
every 5 seconds, so an order changed in another Spotify app appears without a
restart. A return sooner than that reads once the 5 seconds have passed. This
read uses no Web API quota.

Sorting a playlist's table needs every row before the order is final, and
filtering one may need every row before its matches turn up. While
local playback is signed in as the same account, the rows after those already
loaded are read over the playback session 500 at a time, two requests per page
(the rows, then their songs' details), the account's own playlists included,
which otherwise page through the personal app 50 at a time. A page the session
cannot read, or does not answer within 30 seconds, takes the usual route.
These reads use no Web API quota.

Since 0.9.0, a playlist-folder and invitation-permission read requested
before local playback connects waits for that connection instead of being lost.
Sign-out discards the waiting read and any result from the previous session.

Since 0.9.0, a dropped active playback session retains its resolved
contexts and queue in memory. The replacement session restores them after
Connect registration instead of loading only the interrupted song. Unresolved
context pages continue through the new session. The snapshot contains no login
credentials, is never written to disk, and cannot be restored by another
account. The replacement engine starts at the volume being heard. This
recovery applies to unexpected disconnects; changing audio settings still
restarts the engine with its current-track pickup.

A song playing or paused when the session drops stays as it is while the
replacement session connects: the player keeps playing the audio it has
already fetched, and the new session takes that same player over and picks
the song up where it has got to, without loading it again.
Pausing or playing, seeking and the volume during the reconnect work on that
song. Skips, queue changes, shuffle, repeat and a newly chosen song wait for
the new session, at most ten seconds, and run in the order asked once it has
picked the song up; a newly chosen song stops the old one at once. When the
reconnect fails, they fail as they would have without the wait. A song that runs
out of fetched audio, or the next song, which needs a new audio key, waits
for the new session. The song plays on through failed reconnection attempts
that are retried; choosing something else, changing audio settings, signing
out, or a reconnection that gives up stops it. A song that was loading when
the session dropped is not reported as unavailable: the new session loads
it.

A connection can also die without the session noticing, for example when a
VPN comes up or the computer moves to another network: the song's audio
stops arriving, and so does a song chosen next. When the player has said
nothing for 7 seconds while a song plays or loads, Spotifast takes the
connection for stalled; librespot itself gives up after 8 seconds without
audio and skips the song. Waiting for the audio output (a Bluetooth device
opening, say) or for an audio key Spotify is holding back does not count.
The song holds where its audio got to, shown loading, the session is ended
as if it had dropped, and the replacement session loads the same song again
from that point, with the same queue (#999). Pausing while it holds keeps
it paused. Three such reconnects in ten minutes after which no sound
played, or six in half an hour in all, stop the recovery; after that, a
song whose audio does not arrive is skipped as before.

## What the client stores

- Since 0.8.0, shared and personal Web API grants
  and the reusable playback credential use the platform credential store:
  Secret Service on Linux, Keychain on macOS, and Credential Manager on
  Windows, where a copy encrypted for the Windows account with the Data
  Protection API also stays in the data folder for when Credential Manager
  refuses or loses a grant. Since 0.13.4, a portable Windows copy keeps
  that data folder next to its executable, and the first time it makes
  one from the installed copy's state it saves those grants again under
  entries of its own, never moving or deleting the installed copy's
  ([portable copies](/settings-and-files/#portable-copies)). Librespot retains its reusable credential in
  memory; Spotifast owns persistence. The Flatpak has no access to the
  shared keyring: it seals each grant in its state folder with a key that
  the Secret portal keeps for Spotifast alone.
  Version 0.7.1 still uses the older unencrypted files.
  See [migration, sign-out, and storage protection](/settings-and-files/).
- Downloaded audio and artwork, in the cache directory, within the budget
  you set.
- The first time MilkDrop opens with an empty preset folder, in its own
  window, in a mini player skin's visualizer, or behind full screen lyrics,
  the two projectM preset packs are downloaded from GitHub (about 26 MB) and
  stored in the config directory.
- On Windows and macOS, desktop media controls load the cover themselves and
  are given a file, so the full-size artwork is downloaded into that cache
  when a song starts, even when no view on screen is showing it. Linux MPRIS
  carries the Spotify artwork URL for the desktop to resolve and asks for
  nothing extra.
- Lyrics, in the cache directory, for a month. An answer of "no lyrics" is
  kept for a week, then asked for again.
- Liked Songs metadata, scoped to the verified account, in the cache directory.
  This behavior is available since 0.8.0.
  Cached pages less than 15 minutes old need no repeat request. Older cached
  prefixes refresh through the existing Web API grant, one page at a time,
  while the saved rows remain visible. Manual refresh starts immediately.
  Like and Unlike are kept over lagging reads until Spotify confirms them.
- Spotifast has no telemetry, analytics, or hosted service. When the lyrics or Info
  panel is open and neither Spotify nor a local file has lyrics, it sends
  the track's artist, title, album, and length to
  [lrclib.net](https://lrclib.net). On a connection that is not metered it
  does the same for the next song in the queue while the playing one plays,
  so its lyrics are there when it starts. It also checks
  api.github.com once a day for updates. You can turn off automatic checks in
  Settings, or request one there at any time. On macOS, **Check for Updates**
  is also in the application menu. On a connection the system reports as
  metered (Windows), the daily check, automatic downloads, and the large cover
  the media controls show wait for one that is not; a check by hand still
  runs. On macOS, the daily check and automatic downloads also wait while the
  system reports no internet connection.

  On Windows, macOS, and Linux, downloading an update fetches release metadata and
  `checksums.txt` and `checksums.txt.sig` from the project's GitHub release. It
  verifies the manifest's Ed25519 signature against its embedded publisher key
  before downloading the matching binary archive, Windows installer, or universal
  macOS DMG. Spotifast then checks the published SHA-256 digest and the portable
  executable's reported version before offering a restart.
  Update checks, downloads and the restart handoff reuse their HTTP client and
  connections. Applying proxy settings replaces that client, even when the
  policy is unchanged, so System resolves the current proxy again;
  an invalid replacement blocks requests instead of using the previous route.
  Automatic downloads are optional; installation always waits for your click.
  Checks and downloads do not open the update popup. The green update pill opens
  it on request; closing the popup does not cancel a download.
  No Spotify credential is sent. Missing or invalid publisher signatures are
  rejected; the updater does not fall back to trusting unsigned checksums.

  Updates stage their files in a private `.spotifast-update-*` directory beside
  the application so replacement stays on the same filesystem. The directory
  retains the previous executable or Mac app bundle and `result.txt` for recovery and diagnosis.
  Helper startup errors are retained in `helper.log`. On macOS the helper runs
  from a copy of the whole signed bundle in that directory, so replacing or
  restoring the installed app never moves the helper's own code.
  Settings, caches and credential stores are not replaced. Package-manager
  installs keep their package-manager update path. Mac updates verify the bundle
  identifier, version and code signature before replacing the whole app bundle.
  A Developer ID installation also requires the same signing team and a passing
  macOS security assessment. Apps running from a disk image or an App Translocation
  directory must be moved to a writable installation directory first.

## Sample connections

`sample_connections::Provider` uses the shared, credential-free `Http` handle
for GETs to `https://musicbrainz.org/ws/2/` and
`https://api.listenbrainz.org/1/metadata/recording/`. Neither needs a key.

A song is looked up only when its view is opened, or a recording in the view
is clicked. Playing a song sends nothing. A lookup reports each stage as it
arrives, so the view fills in:

1. The song's ISRC, asked for with its recording and artist relationships.
   This one request brings the samples in both directions and the recording's
   credits, and they show at once. A result with another title is ignored.
   Without an ISRC or a match, an escaped search for the title, without a
   version suffix Spotify adds such as " - Remastered 2011", and the first
   credited artist, then for the title as it is. Among results with the
   song's title and artist, a plain copy ranks before a noted version (an
   "explicit", "clean" or "album version" note counts as plain), then a
   length within three seconds, then the closest length, then the search's
   order. The listener never chooses one.
2. The song's other copies. Sample links belong to one recording, and a
   popular song has many, with its links spread over them. The copies share a
   work: the one the recording performs, or, when it names none, the one found
   by searching works for the recordings of step 1. Browsing that work's
   recordings brings 100 copies and their sample links in each request, for up
   to five requests. Samples of every copy with the song's title and artist
   are merged; covers, remixes, live and other versions are not. If no work is
   known, up to two more copies from the search are read on their own.
3. The recording's full credits, including the writers of the performed work,
   and one ListenBrainz request per 100 recordings for every year, cover and
   linked Spotify track. If either fails, the samples stay.

If step 2 fails, the samples found so far show. With none found, the view says
that they could not be loaded and offers **Try again**, rather than that none
are listed. Such an answer is not cached.

Relationships with type ID `9efd9ce9-e702-448b-8e76-641515e8fe62` populate
the two sample directions. Remixes, covers, and interpolations are not
presented as samples. Work credits are read only from the performed work, not
from works it is based on. Artist identities merge contributor roles.

MusicBrainz requests start at least 1.1 seconds apart, including cancelled
ones; only the start is spaced. MusicBrainz often answers 503 when busy and
asks for another try a second later. A 429 or 503 whose `Retry-After` (seconds
or HTTP date) is at most three seconds is tried again, up to six tries in all
and for at most 20 seconds.
A longer one is an error with **Try again**, and its cooldown is kept. The
other hosts take at most two requests at a time, unspaced. Two asks for the
same URL send one request. Each request times out after 20 seconds and
response bodies are capped at 4 MiB.

Answers go to an app-side cache (32 lookups and 512 pictures, one hour each),
so a song seen before opens filled in without a request. Failures are not
kept.

A cover the bulk answer lacks is resolved only for a card in view: from a
linked Spotify track's link preview, or by browsing up to 100 releases with
that exact recording for one with front art, preferring official releases and
original albums. Cover Art Archive supplies 250-pixel images, with redirects
to Internet Archive storage. A Spotify song's own cover takes precedence in
the header.

A portrait first takes the photo of the Spotify artist whose name matches
exactly, through the signed-in Web API's search. Without one, or when signed
out, it uses the contributor's MusicBrainz artist ID and linked Spotify
artist page, whose photo comes from Spotify's documented
`https://open.spotify.com/oembed` link-preview API. Only a known Spotify
artist-photo image ID is accepted. If that has no photo, the artist's linked
Wikidata entity's non-deprecated P18 claim names a Commons file, and the
Commons imageinfo API supplies a thumbnail, author, license and description
page. Only HTTPS Wikimedia image hosts are accepted. Credits show on hover;
HTML metadata is reduced to plain text and embed HTML is never rendered.

A contributor opens the `open.spotify.com` artist page in the artist's
`url-rels`. Without one, the same exact-name search is used, and then the
MusicBrainz artist page in the browser. A recording plays only the exact
Spotify track MusicBrainz links to it; otherwise its button runs an ordinary
in-app search for the title and artist.

Requests run on the backend runtime, use the configured proxy, carry a
contactable Spotifast User-Agent, and, apart from the Web API search, carry
no Spotify authorization. There is no new state file or setting. Closing the
view, choosing another recording, or signing out cancels its tasks; signing
out also empties the app-side cache. Request serials reject late results, and a failure never replaces an
answer the view already shows.

## Collection loading and artwork

Since 0.9.0, opening a playlist, album, artist, or podcast keeps any
title, summary, and cover Spotifast already knows while the complete page is
requested. Controls that need unfinished details stay disabled, and a loading
indicator marks the unfinished content. If the request fails, the known header
stays above **Retry**. A direct link with no known details shows only the normal
loading or error state.

By default, each cover uses the smallest artwork URL present in Spotify metadata
with at least a quarter more pixels than the cover takes on the display.
Spotify's 64-pixel thumbnail serves only covers of 32 pixels or less, so at
100% scaling library rows, cards and page headers use the 300-pixel URL. Of
the usual 25% scaling steps, page headers use the 640-pixel one from 125% and
cards from 175% (to the whole percent, from 114% and 163%). Page tint
extraction and softened loading previews use 64-pixel thumbnails. These URLs
remain unchanged and follow the configured proxy and normal artwork cache.
Choosing an artwork size and reusing known details add no Web API request.

In the test build, starting DJ on the managed Soloist uses the ordinary
Spotify playlist playback request from Soloist 2.1.1.13 onwards, the first
build reported working in [#1152](https://github.com/crmne/spotifast/issues/1152).
The running version decides this, including after a rollback. Older or
unidentified builds still use the playback session to send Soloist the
resolved DJ context and can fall back to a transfer from the built-in player.
While DJ plays, one Web API request reads the details of its next six songs and
the last three, where they are not known yet, so Next and Previous can show
their song at once.
The DJ button uses Connect to change sets on receivers. On a repeat start,
recent Soloist handles narration without an automatic Next. The client
asks for another set only while the repeated opening song is playing.
A pause, manual skip or change of device ends the automatic switch.

When the DJ playlist lists `DJ-Beta-CoverArt-300.jpg` on
`lexicon-assets.spotifycdn.com`, the full-size cover during DJ introductions
uses `DJ-Beta-CoverArt-640.jpg` from the same host through the normal artwork
cache and proxy. The original image remains the thumbnail and serves as a
fallback if the larger download fails.

A cover whose colour could not be read, because its thumbnail did not
download, did not decode or the read did not finish, is read again after five
seconds, then ten, three reads in all, and once more when the network comes
back. Each read goes through the same thumbnail URL and artwork cache; cached
bytes that do not decode are deleted from the cache first, so the next read
downloads them again.

A ready sharp cover stays visible until its replacement is ready. A 300-pixel
grid cover already loaded for the same item can preview a larger page cover
without another download. When only a small known thumbnail is available, a
softened preview may appear while the larger image loads. If the completed
response has no cover, the page shows its placeholder instead of an old image.

Playlists and Liked Songs also download the covers of the songs within a
screen above and below the visible rows, so a song scrolled into view shows its
cover at once. The queue does the same for the songs within two screens, once
the visible rows' own covers have arrived or failed, and the Albums, Artists
and Podcasts grids in Your Library for the cards within a screen above and
below. These use the same artwork URLs and cache as the visible rows and add no
Web API request. On a connection the system reports as metered (Windows), no
cover is fetched ahead: covers load as they come into view.

Resting the pointer on an album's card for a quarter of a second, in Your
Library, search results or an artist's discography, requests that album
ahead of the click, so its page opens complete. Only one such request is on
its way at a time, it waits behind requests you made, and passing over a
card requests nothing. An album fetched this way and never opened is the
first page Spotifast lets go of. Resting on a device button requests the
device list and looks for receivers on the local network, unless the list
is less than 12 seconds old, and the picker opened within 5 seconds shows
that answer without asking again. On a connection the system reports as
metered (Windows), neither is fetched ahead: albums load when opened, and
the device list when the picker opens.

While a song plays, the cover of the next song in the queue is downloaded
once the playing song's cover has arrived, so it shows the moment that song
starts. Lyrics on show read the queue as the queue panel does, every 20
seconds, to know the next song. Opening the queue panel also requests its
Recent tab, and keeps a queue read in the last 20 seconds instead of reading
it again. On a metered connection none of this is fetched ahead.

Since 0.8.0, album and playlist scrollbars can request a distant track
page through the existing session or Web API read path, without fetching all
preceding tracks. These reads run one at a time per list and retain the existing
rate-limit handling. Unloaded
rows are placeholders until their page arrives; scrolling never starts playback.
Liked Songs does the same, one page of 50 songs through the Web API
for each place you stop at.

An artist page shows whether you liked songs of theirs from the Liked Songs
already on this computer. When those were not checked in the last 15 minutes it
asks for one page of 50, which also brings in songs liked since. The rest of
Liked Songs is only read, a page at a time, on the artist's list of liked
songs, as you scroll, sort or filter it. If songs were unliked elsewhere, that
list first reads the ones it had again, as Liked Songs does.

The playlist on screen is checked for changes every five minutes,
or every 15 for your own. Playing from someone else's or Spotify's own
playlist, such as Release Radar, also checks it unless that happened in the
last minute. A check reads the playlist's details once, and its songs again
only when Spotify reports a new version.

## When Spotify pushes back

[Spotify is being slow](/troubleshooting/#rate-limits) explains rate limits
for listeners.

Each Web API session has separate concurrency and rate limits. A `Retry-After`
response pauses only that session. Spotifast routes each request once and
does not retry it through the other app. A playlist read the librespot session
refuses outright, because the playlist is gone or private, is shown as such. A
dropped connection, a read that takes longer than 30 seconds, or a page whose
song details Spotify did not supply in full, hands the read to the Web API
instead of caching rows without songs. A song Spotify no longer has, or
withholds for legal reasons, is an empty row, as the Web API shows it.
Once Spotify has named the account's country, a song read over the session
says whether the account may play it, as the Web API's `is_playable` does: it
plays when it is released, and the song's country restrictions on the
account's catalogue allow it. This is the judgement librespot's player makes
before playing. A withheld song that Spotify links to another release of the
same recording stays unknown, since librespot refuses it and Spotify's own
players may not. Session rows carry the song's ISRC, so a song liked on
another release still shows as liked. When a bulk page times out on the
session, that page and the bulk pages of the next five minutes go straight
to the Web API, skipping both session reads, instead of waiting on the
session again.

While a shared grant is signed in, the playlist list and fallback Made for you
searches go through it even when a personal app is set up, because a personal
app's list leaves out Spotify's own playlists. Without one, they go to the
personal app, and the playlist list comes from the playback session's
rootlist whenever local playback is signed in, as described below. While the
Web API waits out Spotify's limits, the
sidebar and Home show what they last showed for the account, from the cache
described in [Settings & Files](/settings-and-files/).

While local playback is signed in and no shared grant can answer now,
because there is none, or it is still verifying sign-in or waiting out a
rate limit, the playlist list is read from
the playback session's rootlist instead: every saved and followed playlist,
Spotify's own among them, in one request per 500 playlists. The rootlist names
each owner by ID only, so their display names are read from their profiles
over the same session, four at a time, for at most five seconds; a name that
does not arrive in time shows as the ID. A playlist without a cover of its
own keeps the mosaic the earlier list showed for it. For an owned playlist
with songs but no cover, a confirmed write starts the cover checks even when
the header still describes the empty playlist, and so does a confirmed add to
a playlist just created, as Save as playlist does. Spotifast asks for the images
(`GET /playlists/{id}?fields=images`) after 2 seconds. If still missing,
it checks the first 50 entries of `GET /me/playlists` 8 seconds later, using
only the matching cover, then tries the individual playlist once more after
another 30 seconds. A rate limit or exhausted quota stops the retries.
The page and the sidebar take the cover together, also while the sidebar's
list is being read again. A list still waiting on
the shared app when local playback connects is read again this way, and so is
a list read before it connected: a personal app answers that one without
Spotify's own playlists, so those the sidebar already shows stay until the
session's list arrives. If the
session cannot read the list, the request waits for the shared grant, or
goes to the personal app when there is none. The rootlist, owner and header
reads over the session use no Web API quota; the cover checks above are Web API
requests.

Spotify can also explicitly refuse the key needed to decrypt a track. When
that happens, Spotifast stops local playback and leaves the rest of the queue
alone instead of treating every following track as unavailable. This refusal
comes from Spotify; trying again later may work. A banner says so and offers
the device picker, since other Spotify Connect devices fetch their own audio
and keys; [Spotify refused the audio key](/troubleshooting/#audio-key)
explains it for listeners. The banner reads the engine's own event and adds no request.

Before adding songs to an existing playlist, Spotifast checks the rows it
already holds. A known duplicate produces an immediate confirmation naming the
song. The check uses exact track URIs and known recording matches, including
different releases with the same ISRC, a shared artist and durations within
five seconds, or an explicit link from Spotify.
Different Spotify tracks with the same title and main artist and durations
within two seconds can also prompt a similar-version warning. The songs of one
selection are compared with each other the same way, also for a new playlist,
and with songs added to that playlist in the last two minutes.
The playlist checklist shows known similar versions using already-read track
details. Its checked similar rows are informational, so removing one requires
selecting the actual release in the playlist.
Only a playlist that has not been fully loaded needs a background scan.
Playlist hearts also recognize known matches. Artist Popular can search the
catalogue once for a recording code to check playlist IDs without opening
their pages. The playing song and a song whose heart is opened do the same,
at most once every five minutes per code and only when no playlist is known
to hold the song. If the destination playlist contains a plausible duplicate with
missing recording details, the background check reads those details before
deciding. Playlist rows retain their own release and artwork.
While local playback is signed in as the same account,
the scan reads the playlist's song links over the playback session
(`/playlist/v2/playlist/{id}`), 1,000 rows per request without song details,
and uses no Web API quota. Without that session, or when its read fails or
takes longer than 30 seconds, the scan pages through the Web API instead.
Opening the heart's checklist looks for the playing song in the same way in up
to 20 playlists not loaded in full, the playing one first, but only over the
playback session: without it they stay marked as unknown.
Once confirmed, the new rows appear locally at once.
Since 0.8.0,
a drop into an open editable playlist sends its chosen insertion position
through the same Web API grant. Sorted or filtered playlists append instead,
since the displayed positions do not match the stored order. Duplicate checks
and confirmation retain the chosen position; partial loaded pages keep the
correct continuation offset. A
successful write advances the cached playlist to Spotify's returned snapshot
instead of downloading the playlist again. If Spotify cannot answer the scan,
Spotifast preserves the requested edit, says that the playlist could not be
checked, and lets the write report its result.

A device can stream another release of a song under the same track ID and
then reports that release's title, album and cover. The player bar shows the
ones from the playlist, album or queue the song was started from. Only when
none of them holds the song does it show the device's version.

A heart is green when its song is in Liked Songs or in any playlist the account
can edit, and its checklist ticks each playlist that holds the song. To know
this, Spotifast reads the song list of each editable playlist in the background
over the playback session, the same read that removes one copy of a repeated
song: one request per thousand rows, at most two playlists at a time, so the
index takes no more than half of the session's four background read slots. A
playlist is read again only when the library reports a new snapshot for it, and
a failed read waits a minute before it is retried. Edits made in Spotifast
update the index at once and hold back reads of that playlist until Spotify
confirms them. Without a playback session the index waits; it never pages
through the Web API, so it spends none of the Web API quota.

Since 0.8.0, manually reloading an edited playlist waits for all
pending writes and confirmation of the returned Spotify revision before
requesting replacement rows. Current rows, filtering, sorting, and selection
stay visible while it loads. Automatic paging also waits for those edits.
If metadata still reports an older revision, Spotifast reads it again a
second later, up to three times, and keeps loading meanwhile; if it still lags
after that, the page keeps the edits and stops loading without an error. If the
request fails, the page keeps the edits and offers a retry. Refreshing again
retries confirmation without losing the local changes. This uses the
existing playlist requests and adds no periodic polling.

## New releases on Home

Home's **New releases** shelf is read when Home refreshes, and again when
local playback becomes ready. With local playback set up, Spotifast sends
Spotify's own new-releases feed query (`queryWhatsNewFeed`) to Pathfinder
with the session's Login5 bearer and client token, asking for the first 50
albums, EPs and singles. Spotifast never sends the feed's mutation that marks
items as seen, so the bell in Spotify's apps is left as it was. The query
uses no Web API quota.

When local playback is not set up, or the feed cannot be read, the Web API
stands in: the followed artists, 50 to a page, and for each of the first 50
of them its ten newest albums and singles, through the normal personal/shared
app routing, merged and sorted by release date. That answer costs a request
for each artist, so it is kept in memory for an hour. A rate limit, exhausted
quota or expired sign-in stops the remaining artists for that refresh; the
shelf keeps what it showed before.

The **New releases** page lists the songs of the releases on the shelf. Over
the playback session they come from two batched metadata reads, one for the
releases' track lists and one for the songs; without it, from the Web API's
album tracks, one request per release.

## Songs hidden in a playlist

Spotify's own playlists, Discover Weekly and the other mixes made for you,
offer **Hide in this playlist** in a song's menu, as Spotify's apps do. The
hidden songs live in the account's `playcontextbans` collection set on
Spotify's client API, which librespot reads and writes for Spotifast. When
local playback connects, Spotifast reads that set once, 500 items to a
page. Hiding or showing a song greys its row out or brings it back at once,
and sends one write for that song and playlist; if Spotify turns it away,
the row goes back and an error is shown. While a playlist has hidden songs,
playing it plays the songs on screen without them, as a filtered playlist
does, so Shuffle and Repeat follow the shown songs. Hiding needs local
playback; without it the menu entry is not offered.

## Podcasts on Home

Since 0.10.0, Home's **Your podcasts** shelf reads the first page of
saved shows, the same request the library's Podcasts shelf makes, if it has
not been read yet. It then asks for the five newest episodes of each of the
eight most recently saved shows, all at once within the Web API session's
concurrency limit, through the normal personal/shared app routing. Spotify includes each episode's resume point in
those answers. Play uses that position so an in-progress episode continues
rather than starting over. Shows known to be audiobooks are not asked for. These requests
can run when Home refreshes (on opening Home, at most once every ten minutes),
but episodes read for the same saved shows are reused for an hour; a manual
refresh always reads them again, and so does the next Home refresh after a read
that failed for any show or a change to the saved shows. A rate limit, exhausted quota or expired sign-in stops the
remaining shows for that refresh; the shelf keeps what it showed before.

## Album queueing

Since 0.9.0, adding an album, single, or EP to the queue resolves
its songs before sending playback commands. A complete album already loaded
in the app needs no catalogue request. Otherwise, the existing album-track
endpoint is read in pages of 50, with the normal personal/shared app routing
and rate limits. The album URI itself is never sent to Spotify's song queue.
Local playback queues the resolved songs through librespot. A device
elsewhere whose latest cluster push allows an insert into its queue gets the
album, playlist or Liked Songs as one Connect `set_queue` command that adds
every song after Next in queue (see the queue edits below). On another device,
queue writes run one at a time in album order: Web API writes, or Connect
`add_to_queue` commands for a restricted device such as a Sonos. Spotify
counts both against the account, so they share one write budget: writes go
0.3 s apart, and a batch takes at most 20 writes in any 30 seconds, the
player's own commands included, so play, pause and volume keep room. A
`Retry-After` met on the Web API holds back batches on both routes for its
length. Connect's 429 ("Resource has been exhausted") names no wait, stops
the batch, and holds back batches for 30 seconds; its unsent songs wait in
the app. A batch holds at most 20 songs: the rest of a long playlist waits
in the app as the queue's tail and goes out as the queued songs play (see
the queue reference). A later song waits for
the album's writes, and partial queue reads cannot remove the shown album
while those writes are pending. A rate-limited queue write waits for the full
`Retry-After` delay and retries automatically, keeping its place ahead of later
additions. This applies to individual songs too. Sign-out cancels the wait.
A permanent rejection stops the remaining album writes, reports the error, and
removes only the unaccepted additions. Songs already accepted stay queued.
Network failures and server errors are not retried automatically because an
append might already have succeeded.

Playlists read their items through the same session or Web API routes as the
playlist view. Liked Songs uses the signed-in account's saved-tracks read.
Both reuse complete rows already in memory when available. They apply the
table sort selected when Add to queue was clicked, after all pages arrive,
and send the resulting order through the same queue write paths as an album.

## Playlist cover uploads

Since 0.9.0, **Edit details → Change cover** opens the native file
picker. Spotifast reads only the selected JPEG or PNG, preserves its aspect ratio, flattens transparent
pixels onto white, and encodes a JPEG preview. Files must be smaller than 20 MB
and no larger than 8192 pixels per side, within a 128 MB decoding budget.
Encoding reduces the image to fit
Spotify's 256 KB Base64 request limit. **Upload cover** sends that preview to
Spotify; **Save** separately saves the name, description, and visibility.

Uploads use the same shared or personal app routing as playlist edits. Requests
are not retried through another app. The uploaded image stays visible while
Spotify propagates its artwork. A changed URL can still contain an earlier
upload, so Spotifast checks the largest returned image through its normal
artwork cache, off the UI thread. Only matching image bytes or decoded pixels
replace the temporary preview. It makes at most three immediate metadata
rechecks; if Spotify is still catching up or the check fails, the preview stays
and a later page refresh can check again. Once confirmed, later cover changes
from other clients can appear. The selected source file is not copied to the
cache or settings.

Image uploads require renewed Web API consent. If Spotifast asks you to sign
in again after updating, approve the image upload permission. Reconnect your
personal app in Settings too, if you use one. Local playback authorization is
unchanged. Spotify can refuse changes to playlists you do not own.

On Linux the file picker uses a desktop portal, with Zenity as a fallback.
Install your desktop's file chooser portal or Zenity if no picker opens.

## Receivers on the local network

Spotify's device list only shows signed-in receivers. A new librespot or
spotifyd receiver is therefore invisible to the Web API.

Receivers announce themselves over mDNS as `_spotify-connect._tcp` and answer
a small HTTP interface. During the three-second search, Spotifast asks each
receiver for its name and device ID with `getInfo` as soon as its address
is known. Each verified receiver becomes selectable while the search and
other checks continue. An idle Sonos can take a command at once.

Up to four checks run off the UI thread, with two seconds per receiver and
up to six seconds after the search to finish outstanding checks. A reply
for a withdrawn or replaced announcement is ignored. Matching device IDs
are combined. Separate devices can have the same name. These reads send
no account credentials.

When a receiver is selected, Spotifast encrypts the stored librespot credential
with a receiver-specific key and a key from a Diffie-Hellman exchange. The
encrypted value only works for that receiver and exchange. Spotifast does not
save another copy of the credential.

The receiver then signs in and appears in Spotify's device list. Spotifast
uses the Web API for subsequent control requests.

When a device accepts a song, the playback clock advances while the first
position report is on its way. During playback, small differences between
the two clocks close gradually, at up to 25% above or below normal speed.
A seek or a difference of more than two seconds moves the clock straight
to the new position. When Soloist restarts the same song on Previous,
the first playback report confirming the restart resets the clock to the
reported position, even after several quick presses. Only a poll sent
after Soloist accepts the command can confirm it. This needs no extra
requests.

### Restricted devices and Sonos

When a song starts on a restricted device or one Spotify reports without
an id, Spotifast keeps the chosen song highlighted for up to six seconds
while Spotify still reports the previous song, a song picked moments
earlier, or no song. A matching
report confirms the choice immediately. Two reports of a different song
still correct the selection.

Spotify marks some devices as restricted, Sonos players among them. The Web
API refuses every player command for one with "Restriction violated" and
leaves an idle one out of the device list. Spotifast sends commands for a
restricted device over the playback session's Connect state service instead,
as Spotify's own apps do: a transfer, then player commands (play, pause,
resume, skip, seek, shuffle, repeat, queue) and volume, all sent from this
computer's Connect device to that one. This needs local playback enabled,
because the session belongs to it. Playback state is still read from the Web
API, which reports a restricted device while it plays. It may report a Sonos
without its device id. Commands for it, starting a song or playlist included,
then name no device and go to the device the session's Connect cluster names
as playing, which the session knows from the moment it connects.

After choosing a song, Spotifast keeps it on screen during the existing
six-second confirmation window while playback reads still report the song
from before the click, a song picked moments earlier, or no song. A reply
that confirms a matching release can keep the clicked album and cover while
the controls follow the reported playback.

Volume writes over this route spend no Web API requests, so dragging the
volume slider changes a restricted device's volume as the slider moves, while
the Web API reports that device as restricted or without an id. One write is
on its way at a time: the newest level waits for Spotify's answer to the write
before it and goes next, so an older level never lands after a newer one, and
the level at release goes last. A write left unanswered for two seconds stops
holding up the next one. Spotify still limits how often this link changes the
volume, so a drag writes at most every quarter second and at most 20 times in
30 seconds, about five seconds of steady dragging, and writes nothing for 30
seconds after Spotify refuses a write. Past that the slider keeps moving
without writing, and the level at release is always sent. Other devices get
their volume on release.

Spotify does not always report a restricted device as such, for example a
Sonos that another app is already steering when Spotifast starts. When the Web
API refuses a command as restricted, Spotifast remembers the device it named,
or for a command naming none the device the Connect cluster names as playing,
as restricted and sends the same command over the Connect route once, so later
commands go there directly.

While the playback session reconnects after a drop there is no Connect route.
A command for a restricted device asked for then, and any queue edit, waits
for the new session, at most ten seconds, instead of going to the Web API,
which would refuse it. A command for a device Spotify has not flagged goes to
the Web API first and, refused as restricted, over the new session. If the
reconnect fails or takes longer, the command goes the way it would have gone
without the wait.

Moving what this computer plays to a restricted device is a `play` command
that names it, not a transfer. A transfer leaves the device to find its place
from the state this computer published, and a Sonos does not always find it:
given an album at its tenth song it listed the album from the top, and given
a radio it started a new one, seed first. The command names the album,
playlist, artist, show or Liked Songs with the playing song, or for a plain
list, a lone song or a radio the songs on show (the played ones, the playing
one, the ones coming up), with the position, shuffle and repeat as they are
here, and `initially_paused` plus a `pause` when this computer is paused. The
songs queued by hand follow as queue additions, in their order. A shuffled
list is shuffled again where it goes. While a song queued by hand plays, when
another device plays, or when the device refuses the command, the move is a
transfer as before. So is a move of Spotify's DJ, whose songs come from a
session: a `play` naming its playlist starts a new session, and a transfer
takes the running one along, followed by a `pause` when this computer is
paused.

Shuffle Play enables shuffle before starting the context, as it does for
Web API devices. For context plays, if enabling shuffle fails, playback does
not start. On a Web API device, one refusal is the exception: "Restriction
violated" means what plays now forbids shuffle, as autoplay does, so the start
goes first and shuffle follows. If shuffle is refused again, the start keeps
playing in order. On the Web API path, including Soloist, a request that starts
a list of songs rather than a context, such as Liked Songs on Soloist, starts
before shuffle is enabled, because Spotify resets shuffle when it starts such
a list; if shuffle cannot be enabled, the list keeps playing in order. The
Connect path above keeps shuffle before play for every request, and its play
names shuffle too: what plays now, such as Spotify's DJ, may ignore the command
sent before it.

Playing a row of Next up is one `skip_next` command that names the row, as
Spotify's own apps send it: the song's URI, and the row's uid when the latest
Connect cluster push listed that device's next tracks, which tells copies of a
song apart. The device goes to that row itself. The song alone names its first
copy, so a later copy without a uid gets one plain `skip_next` per row down to
it instead. A second click's command, and a Next or Previous pressed
meanwhile, waits for the first one's answer. A click right after a Next counts
its rows from where that Next lands, before the next cluster push shows it,
and a command that fails leaves the count where the device got to: where it
was, or for a Next per row stopped partway, past the rows it passed. A row
without a uid is told apart by the copies of its song after it. A device the
Web API controls, a phone say, gets the same named skip over Connect when the
latest cluster push gave the row's uid and the playback session is signed in
to the same account. Without one, or when the device refuses it, it gets one
Next per row down to the song, the song's own row included (one for the top
row), each sent after the one before it is answered.

Previous on another device shows where it lands before the device answers
when the destination is known. A quick Previous after Next can use the
song that Next left, even before a new Connect push. Three seconds into a
song, Previous restarts it: the app sends a seek to its start rather than
a Previous, because a device given Previous applies its own rule and a
Sonos always steps back. This computer's player does the same, and shows
the song before from the previous tracks its own engine publishes, so
Previous here is as immediate as Next. When the earlier song is unknown,
the current clock continues until the device identifies a new song. Repeated
presses still restart the song once it reaches three seconds. The first
Connect push identifying a new song can update the display before the next
Web API poll. Previous history crosses the delimiter at a context
boundary. With lyrics open, Spotifast prepares the known previous song's
cover and lyrics along with the next song's. It reuses cached details and
requests the previous song's details when they are missing.

Reordering, removing and clearing the songs queued on another device go over
the Connect route to any device, restricted or not, as one `set_queue` command:
the device's queued rows from the latest cluster push, uids kept, in the new
order, then its other next tracks and its previous tracks unchanged, with the
push's `queue_revision`. The app offers these edits only while that push's
restrictions allow `set_queue` and the reorder or removal, and the push's
`queue` provider rows decide which songs show under Next in queue. Each
command logs one line with counts.

After reconnect, Spotify returns the active device and player state at
registration. If no queue update has arrived yet, the first edit can use
that device's revision after checking the song, affected rows and permissions.
Only a later queue update can confirm the edit.

Positional queue drags and removal of an individual upcoming song use the
rows published by the built-in player or the active Connect device. The Web
API supplies track details. A failed metadata refresh keeps the loaded rows;
a matching player snapshot can also supply the list without that response.
During a handoff, the Web API queue read is checked against the destination
and its current track both before and after the read. The Connect session
can identify a receiver that hides its ID from the Web API.
If its queue response covers fewer songs than
the player's list, Spotifast looks up the missing details in batches over
the same-account playback session. It reuses known details, limits the
lookup to one batch at a time, and waits before retrying a failed lookup.
Each edit appears immediately. Spotifast sends a
`set_queue` command and waits for the player to publish the new queue before
sending the next edit with its revision. A new revision with the edited
occurrences and manual rows in place confirms the edit. The player can
change later rows independently, as Sonos does early in a listening session.
A device publishes at most 80 next tracks, so after an insert that runs past
them it lists the songs queued before and the first of those added, and no row
after them: that start, under a new revision, confirms the insert.
A built-in move that only changes which section owns a row can confirm at
the same revision, since librespot calculates it from the upcoming URIs.
Spotifast compares each published queue once while it waits for confirmation.
After 6 seconds it logs what the device published instead,
reads it again, and sends the edit once more from that fresh snapshot; only a
second miss reports an error. Receivers that restrict these edits,
including Soloist through its documented API, omit those controls.

Playing a row of Next up is one `skip_next` command that names the row, as
Spotify's own apps send it: the song's URI, and the row's uid when the latest
Connect cluster push listed that device's next tracks, which tells copies of a
song apart. The device goes to that row itself. The song alone names its first
copy, so a later copy without a uid gets one plain `skip_next` per row down to
it instead. A second click's command, and a Next or Previous pressed
meanwhile, waits for the first one's answer. A click right after a Next counts
its rows from where that Next lands, before the next cluster push shows it,
and a command that fails leaves the count where the device got to: where it
was, or for a Next per row stopped partway, past the rows it passed. A row
without a uid is told apart by the copies of its song after it. A device the
Web API controls, a phone say, gets the same named skip over Connect when the
latest cluster push gave the row's uid and the playback session is signed in
to the same account. Without one, or when the device refuses it, it gets one
Next per row down to the song, the song's own row included (one for the top
row), each sent after the one before it is answered.

Reordering, removing and clearing the songs queued on another device go over
the Connect route to any device, restricted or not, as one `set_queue` command:
the device's queued rows from the latest cluster push, uids kept, in the new
order, then its other next tracks and its previous tracks unchanged, with the
push's `queue_revision`. The app offers these edits only while that push's
restrictions allow `set_queue` and the reorder or removal, and the push's
`queue` provider rows decide which songs show under Next in queue.

Positional queue drags and removal of an individual upcoming song use the
rows published by the built-in player or the active Connect device. The Web
API supplies track details. A failed metadata refresh keeps the loaded rows;
a matching player snapshot can also supply the list without that response.
If its queue response covers fewer songs than
the player's list, Spotifast looks up the missing details in batches over
the same-account playback session. It reuses known details, limits the
lookup to one batch at a time, and waits before retrying a failed lookup.
Each edit appears immediately. Spotifast sends a
`set_queue` command and waits for the player to publish the new queue before
sending the next edit with its revision. Receivers that restrict these edits,
including Soloist through its documented API, omit those controls.

Previous on another device shows where it lands before the device answers
when the destination is known: the song before, the last of the previous
tracks the latest Connect cluster push listed for the playing song. A
receiver that leaves queued songs out of that list can go to another song
than the one shown; its next answer corrects the display. A second quick
Previous steps back again from the song shown, and a quick Previous after
Next can use the song that Next left, even before a new Connect push. Three
seconds into a song, Previous restarts it: the app sends a seek to its start
rather than a Previous, because a device given Previous applies its own rule
and a Sonos always steps back. This computer's player restarts the same way.
Soloist also restarts at once before three seconds when its latest push lists
nothing before the song shown and Repeat is not on for the whole list, since
Spotify's player always lists the songs before and restarts the first one; a
Next or another song chosen since that push, or a history that stops at an
episode, leaves the Previous to Soloist. So does Spotify's DJ, for which it
lists nothing before the first song of a set. Another receiver's empty history
says nothing, so its Previous waits for its answer. Repeat One stays on when
Previous restarts a first song, on this computer too; on a receiver with an
empty history it ends once the receiver names another song.
When the earlier song is unknown, the first Connect push identifying the new
song can update the display before the next Web API poll. Previous history
crosses the delimiter at a context boundary. Spotifast reuses cached details
and requests the previous song's details when they are missing.

Repeat on another device shows the mode just chosen for up to six seconds,
while answers from before the change still report the old one. A change
made from another client in that time shows once the hold ends.

Individual and album queue additions use the same Connect route, one song at
a time. A later addition waits for the whole album, repeated songs keep their
places, and a failed write stops the remaining songs. Signing out cancels
pending commands and forgets the account's restricted-device state. The
playback session must belong to the verified Web API account before it can
control another device.

A Sonos is recognised by its receiver endpoint (`/spotifyzc` on port 1400)
and is offered in the picker from the network even while Spotify does not list
it. Its receiver asks for an OAuth authorization code instead of the librespot
credential. Transfer and player commands go through Spotify using the existing
playback session. If both transfer routes, or a Play, Resume, Next or Previous
to a known Sonos, return HTTP 404, Spotifast probes the receiver again and checks its
device ID and token type.
It then exchanges the session's existing Login5 token at
`https://accounts.spotify.com/api/token` for an authorization code with the fixed
Sonos audience and the `streaming` scope. This exchange follows the playback
session's proxy configuration. The access token and reusable login credential
are never sent to the speaker.

Only the resulting authorization code is sent to the speaker's `/spotifyzc`
endpoint using `addUser`, together with the account username and this computer's
Connect device ID. The probe and this request use the speaker's encrypted port
(1443, TLS 1.3) and never fall back to plain HTTP, so other devices on the
network cannot read the code as it passes. Sonos does not publish the authority
that signs its speakers' certificates, so Spotifast cannot verify them: the
connection is encrypted, but does not prove that the receiver is the speaker it
says it is. LAN requests bypass proxies, do not follow redirects, and limit replies
to 64 KiB. Activation has a 20-second limit. A successful activation is followed
by at most five attempts to complete the original request, 300 ms apart while
Spotify still returns HTTP 404. Transfers retain the session-source fallback.
Play, Resume, Next and Previous are sent again unchanged; one that needs the
playback Spotify still holds on another device first moves it to the speaker.
If there is no playback to move, a successful activation leaves the speaker
selected for the next command, and Play then starts the remembered song there.
Other failures do not trigger activation. Codes and token responses are neither
saved nor logged. If Spotify or Sonos refuses activation, start the speaker in
Spotify once, then select it again in Spotifast.

A Sonos transfer or playback command, waking included, has a 30-second limit,
and the two steps of a shuffled play share one. Requests to a Sonos take
turns, so a speaker is woken once, and Pause or a seek, which never wake one,
land after the command that started it. A new device
choice, including going back to this computer, cancels a transfer still on its
way and drops Sonos commands still waiting.
Other receivers keep the encrypted login blob described above.

## Google Cast devices

Cast speakers, displays and speaker groups announce `_googlecast._tcp`, not
`_spotify-connect._tcp`. They do not run Spotify until a sender starts it.
Spotifast lists them under their Cast name (the `fn` record) without probing
them, because probing one would start Spotify on it.

The picker shows the first resolved Cast announcement immediately while its
three-second browse continues, batching subsequent changes at most every 100 ms.
It retains at most 128 Cast services and one pending UI update, ignores unchanged
advertisements, and bounds provisional rows during receiver churn.
Cast rows do not wait for Connect receiver checks. Reopening or refreshing
the picker during that work shares the scan. Existing rows remain available
during refresh. The completed scan removes departed devices and reconciles
Connect/Cast duplicates.
If Connect probe setup fails, current Cast results still complete the scan and
remove stale rows.
No receiver address is saved to disk or assumed reachable on the next launch.

The active output stays first. Other outputs are ordered by how often they
occur among the last 32 explicit picker selections, most recent first when
counts match, then by name. This combines signed-in devices and receivers
waiting on the network. Only preference keys and their account ID are saved in
`session.json`; another account does not use that ranking, and sign-out clears
it. Choosing an output records the selection, including an attempt that fails;
background discovery and polling never increase its count. There is no new
setting or network request for ranking.

Signed-in outputs use their Spotify device IDs. A waiting Cast receiver uses a
separate hash of its transfer ID, address and port, so another endpoint with the
same advertised name does not inherit that ranking. No raw address is stored;
an address or port change resets this preference. Waiting and signed-in Cast
rows have separate histories. This is an ordering hint, not authenticated
device identity; authentication still happens only on selection.

Starting Spotify on a Cast device needs local playback enabled, because the
playback session obtains the token. When a Cast device is selected, Spotifast
follows the steps of Spotify's own apps:

1. It opens a Cast v2 connection to the device, checks that the device is a
   genuine Cast device (see below), and launches Spotify's Cast receiver.
2. The receiver's `getInfo` reply names the Spotify client it runs as.
3. The librespot session asks Spotify for a token issued to that client and
   to the device's ID (`/device-auth/v1/refresh`, an internal endpoint).
4. Spotifast sends that token to the receiver with `addUser`.

The device ID is the MD5 hash of the Cast name, as in Spotify's apps. The
device then appears in Spotify's device list, and the Web API controls it
like any other device. Right after an earlier sign-in, a receiver can
refuse the first attempt, so Spotifast tries once more. A device that does
not answer within 20 seconds is reported as not answering.

A Cast device presents a TLS certificate of its own, which system trust stores
do not hold, so the connection accepts any certificate. Since 0.13.1, before
sending anything else, Spotifast asks the device to prove it is genuine, as
Chrome does. It
sends a random challenge on Cast's `deviceauth` channel. The device signs the
challenge and the certificate of this connection with its device key, and
sends that key's certificate chain. Spotifast checks that the chain leads to
one of Google's two Cast root certificates, which it carries, that the device
certificate is one for signing, and that the signature is valid. Because only
that signature vouches for the connection's certificate, the connection's
certificate must also be valid now and for no more than four more days, as
Chrome requires. If any check fails, Spotifast stops. It does not start
Spotify on the device or ask for a token, and it reports that the device could
not prove it is genuine. As in Chrome, older devices that sign with SHA-1 are
accepted, and the revocation list a device may send with its answer is not
checked (Chrome only checks it when told to require one). Spotifast 0.13.0
made no such check: whatever answered at the address of the selected device
received the token.

The token is issued for the Spotify client and device ID that the receiver
names in its `getInfo` reply, not the reusable playback credential. Spotifast
does not save or log the token.

## The engine

Playback runs on a separate runtime. Librespot maintains the Spotify Connect
session, exposes this computer as a device, receives transfers, and reports
playback state. If the session drops, it reconnects with the stored credential.
On macOS, while the system reports no route to the internet at all, the
reconnection waits for one instead of retrying. Spotifast asks the system
about the internet as a whole rather than about a Spotify host, so the check
looks up no name and sends nothing over the network.

Since 0.13.2, a playback connection that fails while the network is up, for
example with a connection reset after the computer wakes, is tried again with
the saved playback approval: after 5 and 15 seconds, 1, 2 and 5 minutes, and
then every 10 minutes until it connects. These attempts keep the error on
screen instead of flickering through "Connecting", and they stop when
Spotify rejects the approval, playback is set up again, or you sign out.
**Set up playback here** and **Try again** first reconnect with the saved
approval; the browser opens only when there is none or Spotify rejects it.

On macOS, local playback and track loading declare a user-initiated activity
so App Nap does not throttle them when another application covers Spotifast.
Pausing, stopping, or an output error releases the activity; a song playing
on through a dropped session keeps it. Spotifast's own Soloist counts as local
playback here; playback on any other device does not hold it. The activity
permits idle system sleep and does not keep the display awake.

Local playback and track loading also keep the computer from
sleeping when idle, released at the same moments (#962): on macOS an
activity with idle system sleep disabled (`pmset -g assertions`), on Windows
a system power request (`powercfg /requests`), and on Linux the desktop
portal's Inhibit request for suspend, or a systemd-logind `idle` inhibitor
when there is no portal (`systemd-inhibit --list`). None of them keeps the
display on, and a sleep you ask for still happens.

Since 0.9.0, selecting this computer in the device picker asks Spotify to
transfer playback from the active Connect device. Spotify supplies
the current song, position, playing or paused state, context, and queue together.
This uses the existing playback session's Connect transfer request and needs
no additional authorization. An old or unavailable Web API playback snapshot
does not cause the previous local song to restart or replace the remote queue.

The request goes out from a task of its own. Spotify answers it only after
this computer has taken the transfer it sends meanwhile, and librespot's own
transfer command waits for that answer in the task that takes the transfer:
Spotify gave up after about three seconds and closed the connection, so the
song started late or stayed on the other device.

A plain list, a lone song or a radio on the other device has no address a
transfer can find it by, and arrived as its one playing song with an empty
queue. For those, this computer loads the songs the device's latest Connect
push shows (played, playing, coming up) at the device's position, playing or
paused as it is, and queues the songs queued by hand again. Loading takes
playback over the same way.

A device chosen in the picker stays the target while Spotifast runs, also
while it waits in the tray, until a device list no longer has it. When the Web
API answers 404 to Play for a device named by id, Spotifast reads the device
list once before saying so, because Spotify also sends that 404 now and then
for a device that is still there. A device gone from the list (a Sonos on the
network excepted) is forgotten and the play starts where playback goes
without it: this computer when its player is ready, on Soloist where that is
its player. A device still listed keeps the choice and the play fails with
Spotify's message. The play shows as
asked while the list loads. A new play, a Play press, Next, Previous or
another device chosen replaces it.

A switch to a device can get the same 404: an Echo that has gone quiet stays
in the list but cannot be reached for the first seconds. Spotifast then reads
the device list too, and tries the switch again every two seconds, for up to
20 seconds, while the device is listed. Two lists in a row without the device
end the attempt and forget the choice. It ends with Spotify's message, as any
other error does at once. A new play, a Play or Pause press or another device
chosen replaces the switch.

The engine prepares the next two songs of the queue while one plays, so Next
starts the following song without waiting for it to load. For each, it reads
the song's metadata and fetches the first 128 KB of its file from Spotify's
CDN, about three seconds of audio at 320 kbit/s, and keeps them in memory; for
the next song it also asks for the audio key. A song already in the audio
cache is not fetched again. Nothing is wasted when the song then plays: its
load uses what was fetched. Skipping further than two songs ahead loads the
song as before, and a song skipped past before it has loaded stops loading.
These requests go through the playback session and use no Web API quota.

Audio keys are asked for one at a time, at least 200 ms apart. When Spotify
refuses one, the session waits 3 seconds before asking for any key, then 5,
then 10 after each further refusal in a row, and a key that arrives ends the
wait. The song being loaded asks again after each wait, up to three times,
before Spotifast reports the refusal; the next song's key is not prefetched
during a wait.

When playback moves away from the selected device to another device
that is playing, the controls follow it. A Connect push or a playback
poll can report the move, even when the new device first reports paused,
as it often does while another app starts the move. During a play or transfer started in Spotifast,
the controls wait for a poll sent after the request settles to confirm the
switch: the answer to an earlier poll may still describe playback from
before the choice. Each switch has its own request number, so returning to
the same device cannot let an earlier reply settle the new switch. After a
transfer is accepted, Spotifast gives it ten seconds to settle, then checks
playback once even if Spotify sends no more changes.

If you press Pause while the move is in doubt, Spotifast asks the active
player to pause. Connect can identify a Sonos even when the Web API omits
its device ID. If the same song starts on the destination within six seconds
of that press, Spotifast can repeat Pause there once. A new play or device
choice cancels that follow-up.

Spotify also pushes the Connect cluster to the session over its existing
Dealer connection whenever playback changes anywhere. Spotifast reads the
active device, collection, song and its position, play or pause, shuffle,
repeat and the active device's volume from each push. A new volume alone is shown straight from the push,
so a volume turned on the speaker itself follows as Spotify reports it and
costs no request. When anything else changed for another device, Spotifast
asks the Web API for playback instead of waiting for its next regular
poll. If a playback read is already pending, it finishes first; changes
received after it started are folded into one follow-up. Any read started
after a push already covers that change. Pushes are ignored when this
computer is the active device both before and after. A seek on another
device counts as a change: the song is more than two seconds from where the
push before put it by then. The position updates Spotify sends as a song
plays on cause no request. Polls caused by pushes are at least a second
apart. The regular poll continues unchanged as a fallback, and without
playback enabled there is no session and nothing is pushed.

Local playback has one output on every platform, fastframe-audio: CoreAudio on
macOS, WASAPI on Windows, and on Linux PipeWire when it is running, otherwise a
PulseAudio server, otherwise ALSA directly. It talks only to the local sound
system. On PipeWire and PulseAudio the stream is named **Spotifast** in system
mixers (`application.name`, with the `spotifast` icon), with **Spotify
playback** as its media name and no media role, so its volume is remembered
for Spotifast rather than shared with other music players.
The same session checks releases that the Web API calls `single`, so confirmed
EPs can carry their precise label. One metadata request
(`/extended-metadata/v0/extended-metadata`, `ALBUM_V4`) checks up to 50
releases at a time, and up to 200 more wait for the next requests; a
release past those keeps its `Single` label. Spotifast deduplicates these
checks while the app session is active. If the engine reconnects, an
interrupted check may be tried again; if metadata is unavailable, its label
stays `Single`.

The same endpoint, asked for `EPISODE_ACCESS`, says which podcast episodes on
Home, a podcast's page, in search and among saved episodes only the podcast's
subscribers can play. One request covers up to 50 episodes, and each episode
is asked about once while the account stays signed in. A request that fails,
or takes longer than 20 seconds, ends that check. An episode Spotify does not
clearly mark stays playable.

The engine discovers access points through `apresolve.spotify.com` and
connects over TCP in the resolver's preference order: port 4070 first,
falling back to 443 and 80. Only outbound connections are needed; no
inbound ports have to be open.

Each socket setup and handshake shares a five-second deadline. The pinned
librespot version can try up to six access points and retry each connection
once. Spotifast allows 75 seconds for the whole engine connection, giving
stalled endpoints more time to fall back. Resolving access points,
authentication, and other setup also use that outer deadline, so reaching
every fallback endpoint is not guaranteed.

Since 0.8.0, the access-point and Dealer TCP connectors resolve
names off the playback runtime thread and try all returned addresses. If
the preferred IPv4 or IPv6 route stalls, the other family starts after
300 ms. DNS, TCP setup and any HTTP proxy tunnel share a five-second limit.
The access-point handshake still shares its existing five-second budget;
the Dealer's WebSocket TLS verification is unchanged.

When a proxy is configured, only its name is resolved locally. The target
name is sent through CONNECT, and a proxy failure never falls back to a
direct connection. Proxy URLs and credentials are not logged by this
connector. The change adds no destination or background polling.

## Proxy

Since 0.9.0, Settings → Proxy has four modes:

- **Off**: a direct connection. Environment proxy variables are ignored.
- **System**: `HTTP_PROXY` / `HTTPS_PROXY` / `ALL_PROXY`, and on macOS and
  Windows the OS proxy. This is the default.
- **HTTP**: a configured HTTP proxy: host, port, and optional login.
- **SOCKS5**: a configured SOCKS5 proxy: host, port, and optional login.
  Spotify hostnames are resolved by that proxy.

The mode selects the protocol. Host and port are separate fields.
These settings apply to Spotifast's requests. The external browser used
for Spotify approval keeps its own network and proxy settings.

The Web API, artwork, lyrics, sample connections, update checks and downloads, and MilkDrop preset
downloads follow that mode. Update downloads retain their release-host redirect
restrictions and checksum verification. Local receivers on the LAN are never sent through a proxy.

Local playback can only use an unauthenticated, plaintext HTTP proxy: that is
what librespot's CONNECT client supports. Proxy login still covers catalogue
and control, but the engine then connects to Spotify directly. SOCKS5 behaves
the same way for local playback. System uses the same proxy reqwest would
(environment variables, and the OS proxy on macOS and Windows) only when it
is an unauthenticated `http://` endpoint; authenticated, `https://`, and SOCKS
system proxies are ignored by the engine. Applying a proxy choice restarts
local playback when it changes the endpoint used by the current connection,
including when the system proxy has changed since that connection started.

Off and System apply immediately. HTTP and SOCKS5 apply when you press
**Apply settings**. The same choice is on the sign-in screen, so it can be
set before the first grant. The expanded sign-in form scrolls in short windows.
Manual edits remain drafts until the backend
accepts Apply or Sign in. Saving another preference does not save those drafts.
A configuration that cannot be built produces an error without silently
switching to a direct connection. Applying a valid configuration repairs it.

On startup, network work waits for the protected proxy password to be restored.
That lookup runs on the credential worker and does not block the interface or
shutdown. The password belongs to its host, port, and username; editing any of
these fields clears it. See [password storage and migration](/settings-and-files/).

## Upcoming albums and countdown links

Artist discovery reuses the `queryArtistOverview` request for play counts with
`includePrerelease: true`. Discovery waits for the same-account local playback
session to be ready and requires an already verified Web API grant. This also
applies when Soloist handles playback: its player connection alone does not
supply the overview. Without both prerequisites, a fresh artist visit can omit
the countdown card. Its optional `preRelease` supplies the countdown URI,
title, artwork and release instant. The card is kept in memory per signed-in
account and cleared on sign-out. Successful overviews, including those without
a countdown, are revalidated after ten minutes while the artist is viewed. This
allows newly announced or replacement countdowns to appear without restarting.
Refreshing the artist asks again; a failed read
keeps the previous card, and a card past its release instant is not drawn.
Artists with no popular tracks still request the overview. No library write is
sent until the listener opens the countdown page and presses Pre-save.

`spotify:prerelease:` and Spotify prerelease share links require the same-account
local playback session. The session's extended metadata kind 138 resolves the
prerelease URI to its real album URI, cover, artist and release instant. They
are different IDs. Pathfinder `getAlbum` reads the ordered track preview and
playability using Login5 and the client token through the existing configured
HTTP client. These reads do not use Web API quota. Hidden positions
remain visible, and unavailable rows never enter playback or shuffle lists.
A countdown page read before its release instant is kept until that instant
passes. Opening the album afterwards, from the library or anywhere else, or
leaving the page open as the countdown ends, replaces it with the ordinary
album page and its one normal album read, so the released songs play without
a restart.

Collection membership uses `/collection/v2/contains`. Pressing Pre-save or
Pre-saved sends one explicit `/collection/v2/write` for the resolved album URI and
then checks membership. Writes use the configured proxy with transport retries
and redirects disabled. Opening the page never changes the library. Both use
the existing session's authorization, with no new OAuth permissions or stored
credentials. Failed confirmation leaves state unknown and offers a fresh read;
it never automatically repeats a mutation. Requests have a 20-second deadline.
Sign-out cancels work, stale session/page generations are ignored, and a new
link or history navigation cannot be overwritten by an older response.

## Removing repeated songs and local files

Removing a song from a playlist uses the Web API's `DELETE
/playlists/{id}/items`, which removes every copy of the song and rejects
`spotify:local:` URIs. When the playlist holds the removed song more than once
or the removal includes a local file, Spotifast instead reads the
playlist's rows and revision over the session (`/playlist/v2/playlist/{id}`)
and sends one `/playlist/v2/playlist/{id}/changes` request through librespot
that removes the picked rows by index, based on that revision, with the
session's own authorization. Spotify refuses the change if the playlist
changed since. The request is sent once, never retried, and has a 20-second
deadline. A row that is no longer
in the playlist removes nothing; the playlist reloads and shows the error.

## Optional Soloist player

[Soloist setup](/soloist/) describes the optional Spotify-owned player.
Spotifast downloads it directly from Spotify, stores its personal key in the
system credential store, and starts one child with a loopback-only WebSocket.
The device must appear in the signed-in account's Spotify device list before
local control is enabled. For the first twenty seconds after Soloist signs in,
Spotifast asks for that list once a second, then every twelve seconds. Basic
commands and state use the local API. Queue reads check the playback state
on either side of the queue response on one loopback connection. They
keep Soloist's manual queue boundary and repeated context rows. A fresh
Connect confirmation can hold the app's own edit while Soloist catches up.
Collection starts keep their
offset through the existing playback request.
Library and metadata connections remain available through the existing Web
API and librespot session. Positional queue edits use the same-account
librespot session's Spotify Connect queue commands when the active Soloist
device publishes a queue that accepts the edit. Signing out stops the child
and deletes its saved key and pairing data. Soloist's own streaming traffic
is not routed by Spotifast's proxy settings.

A list of tracks started through the Web API has a temporary `spotify:webapi:`
address. After a move to Sonos, that address can become `-` or an empty
string. Soloist rejects all three as playlist links. When moving the list to
Soloist, Spotifast takes the available tracks from the active device's
Connect queue on the same account. The position accounts for the reported
playback speed. A paused song stays paused unless the switch requests a
resume. Songs queued by hand follow in order. A failed queue write stops
the additions and reports how many songs stayed behind. Named
playlists, DJ sessions and a song playing from the manual queue still use
Spotify's normal transfer.

On Linux with PipeWire as the audio server, the managed child is given a
private input through `--pipewire-device`, and through `PULSE_SINK` for a
Soloist that plays through pipewire-pulse instead. A PipeWire with no sink or
sound card, running beside PulseAudio, carries no route, and the child is
started with `PIPEWIRE_REMOTE` naming a remote that doesn't exist, so it plays
through PulseAudio. Native PipeWire streams apply the existing equalizer and
feed the visualizers before volume, then play through the default output.
Only that child's stream is held at unity gain; its documented volume events
set the final processed gain. The child's internal PipeWire stream class
keeps it out of the PulseAudio compatibility layer's playback-stream list.
The processed stream uses the same mixer name and icon as the built-in
player. The route is temporary and local, and writes no audio to disk.
The Mac native-audio route also reroutes the owned child.
Once its private tap mutes direct output, the loopback API sets source volume
to 100% and confirms that level from playback state or a volume event.
Subsequent volume-change events from Spotify update Spotifast's output fader,
then restore the source to 100%. Reset echoes and state snapshots never
replace the output fader. Windows capture only observes the direct output,
so this volume policy is not applied there; the visualizer copy is divided by
Soloist's own volume gain instead.

Home's **Recommended for you** shelf uses the Web API recommendations endpoint.
When that endpoint returns HTTP 403 or 404 and no recommendations have loaded,
the shelf is omitted instead of displaying an error with a Retry button.
Previously loaded recommendations remain visible. This is not a permanent
capability decision: refreshing Home tries the request again. Network, sign-in,
rate-limit and server errors retain their normal error handling. No alternate
recommendation source is substituted.

## Skipping songs already in a playlist

Adding songs checks the destination's cached rows first. A complete playlist,
or finding every selected song in a partial playlist, answers locally. Otherwise
the existing Web API duplicate check reads playlist pages until every selected
URI is found or the playlist ends. A partial cache finding only some of the
selected songs cannot identify all duplicates. **Skip duplicates** adds only
selected URIs absent from that answer, in selection order at the requested
position. Before adding, it also excludes songs now known to be present,
including songs added while this confirmation was waiting. If every selected
song already exists, it sends no write.
