# Música (orkestri.music)

A music card linked to your terminal (its name on the canvas, "Música" by default). Spotify, through the card:

- `orkestri code "Música" now`: what plays (`playing <track> - <artist> on <device>`) or `nothing playing`
- `orkestri code "Música" play "song or artist"` plays the first song found; `play playlist "name"` a playlist;
  `play spotify:<uri>` that item; `play` alone resumes
- `orkestri code "Música" pause` / `next` / `prev`
- `orkestri code "Música" search "text"`: songs and playlists, one per line with their `spotify:` uri
- `orkestri code "Música" playlists`, `devices`, `device "name"` (plays on that Spotify app)

A YouTube Music player portal: `orkestri portal music "YouTube Music" play|pause|next|prev|now`.

Change the music only when the person asks. "Nenhum Spotify aberto" means no Spotify app is open on their devices.
