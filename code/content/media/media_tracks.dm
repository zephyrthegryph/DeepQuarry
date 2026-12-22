//
// Load the list of available music tracks for the jukebox (or other things that use music)
//

// Music track available for playing in a media machine.
/datum/track
	var/url as text|null // URL to load song from
	var/title as text|null		// Song title
	var/duration as num|null	// Song length in deciseconds
	var/artist as text|null		// Song's creator
	var/genre as text|null		// Musical genre
	var/secret as num|null		// Show up in regular playlist or secret playlist?
	var/lobby as num|null		// Be one of the choices for lobby music?
	var/casino //: num|null

/datum/track/New(url as text, title as text, duration as num, artist = "" as text, genre = "" as text, secret = 0 as num, lobby = 0 as num)
	src.url = url
	src.title = title
	src.artist = artist
	src.genre = genre
	src.duration = duration
	src.secret = secret
	src.lobby = lobby
	src.casino = casino

/datum/track/proc/display() as text
	var str = "\"[title]\""
	if(artist)
		str += " by [artist || "Unknown"]"
	return str

/datum/track/proc/toTguiList() as /list /*returns: list(text = null|num|text)*/
	return list("ref" = handle_of(src), "title" = title, "artist" = artist, "genre" = genre, "duration" = duration)
