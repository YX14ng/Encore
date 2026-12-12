# How Encore works

The details behind each feature: where Encore keeps things, what it asks YouTube for and why it
works the way it does. The [README](../README.md) has the short version.

## Signing in

Signing in happens in a small window of Encore's own (WebKitGTK), the way Pear Desktop does it:
you sign in to Google there, and the session belongs to Encore alone. A session read from your
browser stops working as soon as that browser renews its cookies, often within minutes, so reading
it from a browser or a cookies.txt is only offered as another way. The window keeps its browser
profile (the Google sign-in) in `~/.local/share/encore/web/`, readable by you only, and Encore
keeps the YouTube cookies in `~/.local/share/encore/rustypipe/`. While Encore is open it renews a
session from its window the way an open YouTube tab does, about every ten minutes; a session read
from a browser is left alone, since renewing it would sign the browser out.

When YouTube stops accepting the session anyway, Encore signs in again by itself: it opens the
same page with no window, and Google, still knowing your account, sends it back to YouTube Music
signed in, in a second or two. Only when Google wants your password again does a banner offer to
sign in, and the saved library stays on screen meanwhile; the account screen says how long the
session has worked. Signing out deletes the browser profile too. What happened is written to
`~/.cache/encore/session.log` (times and outcomes, never cookies).

## The queue

The queue button in the top bar swaps the lyrics panel for the queue: the song that is playing and
the ones up next, which you can jump to, move up to play next or take out. The + on any song row
adds it to the end of the queue (or plays it when nothing is queued).

With autoplay on (the switch in the queue panel, on by default), the queue does not end: when
the last song starts, Encore asks YouTube Music for that song's radio and adds the songs it does not
already hold under "Autoplay", where they play after the ones you picked. Songs you add with + go
before them. Clearing the queue brings new similar songs; turning autoplay off (or repeat) makes
the queue stop at its end. A guest in a listen-together session follows the host instead.

## Playlists

Signed in, "New playlist" in the sidebar makes a playlist on your YouTube Music account (private,
unlisted or public). The playlist button on any song row adds it to one of your playlists, or to a
new one; in your own playlists the ✕ takes a song out. Any playlist can have a cover of your own
(the Cover button on its page): YouTube Music has no way to change it, so the picture is kept on
this computer, as a 600 px square in `~/.local/share/encore/covers/`, and shows in the sidebar, the
cards and the playlist page.

## Artists and Explore

An artist opens on a page of its own: the banner with the name and subscribers, Play (the top
songs), the artist's radio and Download, then the top songs (See all opens every song), albums,
singles and EPs, playlists that feature the artist, similar artists and what YouTube Music says
about them. Explore, in the sidebar, shows moods, new releases, the charts (YouTube Music gives
them as playlists for your country), top artists, new music videos and genres; a mood or genre
opens a page of playlists. Back goes to the screen you came from.

## Your library

Signed in, "Radio & mixes" shows the mixes YouTube Music makes for you (My Supermix, Discover
Mix, the mood mixes…) and radios from your history; "Artists" lists the artists of the songs in
your library, "Subscriptions" the ones you subscribed to, and "Podcasts" your saved podcasts and
"Episodes for later". rustypipe has no call for these pages, so Encore reads their cards from
YouTube Music's answer (`src/browse.rs`).

## Playback

Songs follow each other with no gap: once the next song is downloaded, it is queued in mpv, which
goes on into it without reopening the sound output. With crossfade on, the fade takes over.
The two songs after it are downloaded ahead too. Signed in, a song that is not in the cache yet
takes about three seconds (yt-dlp starting and the download); signed out, YouTube puts an ad
before it and its stream only works once the ad would have played, so yt-dlp waits about six
seconds more. Meanwhile the player bar already shows it with "Loading…" and the previous song
stops.

Shuffle is Encore's own, not YouTube's: albums, playlists and the library's song lists have a
Shuffle button, and Play with shuffle on starts from a random song too, so no song always comes
first. The order is a uniform random one (Fisher-Yates, seeded anew each start); songs of a
playlist that load after it started playing land at random places among those still to play.
The library loads every saved and liked song, so the oldest ones are in the mix too.

Long lists (a playlist of a thousand songs, the library's songs, likes and history) only build
the rows in sight and download covers as they scroll into view (`src/virtual_list.rs`). A long
playlist shows its first hundred songs at once and loads the rest a page at a time; albums and
playlists opened lately show at once as they were left while a fresh copy loads.

## Lyrics

Lyrics come from YouTube Music alone (`src/lyrics_source.rs`): the synced lyrics its phone app
shows, which follow the song line by line, or the plain lyrics of its Lyrics tab when a song has
no synced ones. With the "Translated lyrics" plugin, each line also shows in the language of the
interface, small under it, as YouTube Music translates it (with Google Translate); songs already
in that language have no translation (`src/lyrics_translation.rs`).

Synced lyrics can be scrolled by hand (they slide back to the line being sung four seconds
later), and clicking a line jumps to where it starts.

Japanese, Korean and Chinese lyrics also show each line in the Latin alphabet, small under it
(the "Romanized lyrics" plugin, on by default; songs in the interface's language are left alone).
Japanese is split into words with lindera and its IPADIC dictionary, which reads kanji in context
(君 is "kimi"), and written in Hepburn ("kimi no namae wo yonde iru"); Korean follows the Revised
Romanization with its sound changes ("byeolbichi", "gamsahamnida"); Chinese is pinyin with tone
marks. The dictionary is downloaded once while building and embedded in the binary, which makes
it about 45 MB larger (`src/romanize/`).

## Sound

The audio screen (the equalizer button in the player bar) also picks the sound output (the
system's default or any PipeWire device; a saved device that is unplugged gives way to the
default), has a compressor that evens out loud and quiet parts (Light, Medium or Strong, between
the equalizer and normalization), and can skip silence: ffmpeg's `silencedetect` listens to the
first 20 and last 30 seconds of each downloaded song, and mpv starts and ends the song where its
music does (`src/silence.rs`). Silences inside a song stay.

The mouse wheel over the volume bar moves the volume by 1, 2, 5 or 10 % a notch (picked on the
audio screen; touchpad scrolls add up to notches), and the bar shows the percentage while the
pointer is over it.

The audio quality is Low (Opus around 60 kbit/s), Normal (around 130 kbit/s, the best YouTube
gives anyone) or High: with YouTube Music Premium, Opus around 256 kbit/s. Signed in, yt-dlp
gets the session for every download (with Premium that means no ad and no wait for one), in a
cookies file that only the user can read (`~/.local/share/encore/yt-dlp/`), written for that one
download and deleted when yt-dlp ends. yt-dlp warns that accounts used this way can get blocked
for a while; the audio screen says so.
Each quality has its own cache folder (`~/.cache/encore/audio-low`, `audio`, `audio-high`).

## Likes and dislikes

The thumbs in the player bar like and dislike the playing song on YouTube Music (signed in;
`src/rating.rs`). YouTube does not say how a song was rated, so a song shows as liked when it is
in Liked Music and as disliked when it was disliked in Encore, which keeps those in
`~/.local/share/encore/disliked.json`. With the "Skip disliked songs" plugin (on by default),
disliking the playing song skips it, and so does a disliked song that comes up again.

## Now playing, video and visualizer

Clicking the song in the player bar opens the now playing page, like Pear's
(`src/now_playing.rs`): it slides up over the window with the cover (or the music video) in the
middle, a Song / Video switch above it, and the queue and the lyrics in tabs beside it; the
chevron or Escape closes it. The video button opens it straight on the video, and in the full
screen view the video fills the screen instead (`src/video/`). Songs on YouTube Music are album audio; signed in, YouTube Music names their music
video and where the two line up, and a music video that plays as itself is its own picture.
yt-dlp downloads the picture alone (up to 720p, into `~/.cache/encore/video`) and ffmpeg turns it
into frames that follow the song's position; the sound still comes from mpv, with the equalizer
and the rest. Closing the page (or leaving full screen) turns the video off.

The Visualizer plugin (on by default) shows bars that move with the music in the full screen
view (`src/visualizer.rs`): when a song starts, ffmpeg decodes its file and an FFT measures 48
bands, 30 times a second, which the bars read at mpv's position.

The mini player button in the player bar shrinks the window to the cover, the song and the
controls and keeps it above other windows; the same button brings the full window back. The badge
next to the song shows the playing file's codec and average bitrate (YouTube's Opus is usually
around 130 kbit/s).

## Listen together

The people button in the top bar opens the together screen. **Host** opens a port (41730 by
default) and makes an invite (`encore:<address>:<port>:<token>`); friends paste it under **Join**,
or, with the Discord plugin on, use "Ask to Join" on your Discord profile or an invite you send
from a chat (their Encore must be open). Each Encore downloads the songs itself and follows the
host's song, position and pauses. Friends on the internet need your router to forward the port.
They connect straight to your computer, so they see its address and you see theirs. Details:
[`docs/superpowers/specs/2026-11-14-encore-together-design.md`](superpowers/specs/2026-11-14-encore-together-design.md).

## Languages

The interface comes in 15 languages (`src/i18n.rs`, texts in `locales/*.yml`): English,
简体中文, 繁體中文, हिन्दी, Español, العربية, Français, বাংলা, Português (Brasil), Русский, Bahasa
Indonesia, Deutsch, Italiano, 日本語 and 한국어 — the ten most spoken languages, Traditional
Chinese, three of the largest music markets, and Italian. It follows the system's language unless another is picked
under Settings → Appearance, and YouTube Music is asked for its own texts in the same language.
Arabic is translated, but the layout is not mirrored right to left.

## When something goes wrong

Encore keeps short records in its cache folder (`~/.cache/encore/`) so a problem can be traced
afterwards, with times and song ids but never cookies: `playback.log` (songs asked for,
downloaded, started and finished, and on Windows the daily `yt-dlp -U`), `session.log`
(renewing the session, signing in again), `files.log` (a saved file that could not be read, kept
beside itself as `<name>.bad` instead of being overwritten) and `crash.log`: when Encore panics,
the version, the thread, where it broke and the calls that led there (`src/crash.rs`). Each
record starts over past 256 KB, keeping the previous one as `<name>.log.old`.

The files Encore saves stay readable by later versions: a test reads samples of each file as
Encore 0.9 writes them (`tests/saved-0.9/`) and fails if a value would be lost.

## Requirements

Runtime requirements: `mpv` (libmpv), `yt-dlp` and `deno` (yt-dlp runs YouTube's player code
with it) installed on the system; on Linux, WebKitGTK 4.1, GTK 3 and libsoup 3 for the sign-in
window; `ffmpeg` for skipping silence, the visualizer and music videos (without it songs play
whole, with no bars or video). The Windows installer and the Flatpak bring all of them.

## Keyboard and mouse

| Keys | What they do |
| --- | --- |
| Space | Play or pause |
| ← / → | Go 5 seconds back or ahead |
| Ctrl+← / Ctrl+→ | Previous or next song |
| ↑ / ↓ | Volume up or down (in the search box: go through the suggestions) |
| M | Mute or unmute |
| F11 | Full screen view |
| Ctrl+F or / | Search |
| Tab / Shift+Tab | Next or previous text field |
| Alt+← / Alt+→, the mouse's side buttons | Back and forward through the screens |
| Escape | Close a menu, a dialog or the search suggestions, leave the full screen view, or close the now playing page |

Back first closes what Escape would close. Keys typed into a text field stay there.

## Last.fm

Scrobbling needs a Last.fm API account of your own; it is free. On the account screen, "Create an
API account" opens <https://www.last.fm/api/account/create> (the callback URL can stay empty).
Paste the API key and the shared secret it shows into the two fields and press "Save and connect":
Encore opens Last.fm's approval page, and once you approve it, scrobbling starts. "Use another API
account" forgets the account and the session.

The API account, the session key and the scrobbles waiting to be sent are kept in
`~/.local/share/encore/lastfm/`, readable only by you. Whoever prefers the environment can set
`ENCORE_LASTFM_API_KEY` and `ENCORE_LASTFM_API_SECRET` instead; they win over the saved account.
