// The Game folder: how to play, outside the game world. Written text (wiki markup, wiki.dm), read from the code it describes: the default
// keybindings (code/content/keybindings/keybinding_defaults.dm), the escape menu (code/content/client/escape_menu.dm) and the say path
// (code/content/mob/say.dm, mob/living/say.dm, mob/speech_toppings.dm). A test checks every default key, escape-menu button, radio key and text
// marker is named on its page, so a change to the game that these pages miss fails there.

/datum/wiki_page/game

// ---- Controls: one page per kind of action ----

/datum/wiki_page/game/controls_movement
	id = "game/controls/movement"
	title = "Movement"
	path = "Game/Controls"
	summary = "Walking, facing and nudging your sprite."
	body = {"Every key here is shared by humans and cyborgs. Arrow keys and WASD do the same thing, so use whichever hand you prefer. Any key can be changed in the hotkeys window (Escape, then Hotkeys).

| Action | Keys | What it does |
|---|---|---|
| Move north, south, east, west | North, South, East, West (the arrow keys) | Walk that way. Hold the key to keep walking. |
| Move up, left, down, right (WASD) | W, A, S, D | The same walking, on the letter keys. |
| Face north, south, east, west | CTRL+North, CTRL+South, CTRL+East, CTRL+West | Turn to face that way without moving. |
| Keep facing north, south, east, west | ALT+North, ALT+South, ALT+East, ALT+West | Face that way and stay facing it while you move, so you can back away from something. |
| Shift north, south, east, west | CTRL+SHIFT+North, CTRL+SHIFT+South, CTRL+SHIFT+East, CTRL+SHIFT+West | Nudge your sprite one pixel that way inside its tile, up to 16 pixels, to stand at a table edge or in a doorway. |
| Shift, Ctrl and Alt (held) | Shift, Ctrl, Alt | Tell the game the modifier is down so shift-click, ctrl-click and alt-click work. Leave these as they are. |
| Move up a level | none | Move to the level above, where there is a way up where you stand. |
| Move down a level | none | Move to the level below, the same way. |
| Climb down the wall you stand on | none (humans) | Climb down the face of the wall at your feet. |

> \[!info] Looking up or down a level without moving is a client key: see \[\[game/controls/client|Client]].
"}

/datum/wiki_page/game/controls_mob
	id = "game/controls/mob"
	title = "Mob"
	path = "Game/Controls"
	summary = "Hands, throwing, resting and your own character."
	body = {"Keys for what your character does with itself. Humans have a few more keys than cyborgs: a cyborg has no Q and E hand keys, and uses Q to put away \[\[game/controls/robot|a module]].

| Action | Keys | What it does |
|---|---|---|
| Swap hands | NORTHEAST (Page Up) | Switch the active hand. |
| Select left hand | Q, CTRL+Q (humans) | Make the left hand active. Press it again while it is active to use the item it holds. |
| Select right hand | E, CTRL+E (humans) | The same for the right hand. |
| Toggle throw mode | SOUTHWEST (End), R, CTRL+R | Turn throwing on or off. With it on, clicking a target throws the item in your active hand at it. |
| Drop held item | NORTHWEST (Home) | Drop what is in your active hand. |
| Use held item (Page Down) | SOUTHEAST (Page Down) | Use the item in your active hand. |
| Use held item | none | The same action, free for a key of your own choosing. |
| Stop pulling | DELETE | Let go of whatever you are pulling. |
| Pull something nearby | none | Pull a thing next to you. |
| Rest | U | Lie down, or get back up. |
| Resist | B (humans) | Struggle against a grab or whatever holds you. It has a short cooldown. |
| Succumb to death | none (humans) | Only when you are in critical condition and want to die. It asks you twice, and should be used sparingly: to end a scene, not to avoid care. |
| Toggle AFK | none | Mark yourself away from the keyboard, or back. |
| Notes | none | Show the notes you keep for this round only. |
| Examine a mob you can see | none | Examine someone even when you are inside something that blocks your view of them. |
| Vore panel | none | Open the vore panel. |

> \[!tip] Q and E are hand keys: tap one to pick a hand, tap it again to use what is in it.
"}

/datum/wiki_page/game/controls_communication
	id = "game/controls/communication"
	title = "Communication"
	path = "Game/Controls"
	summary = "Say, whisper, emote, OOC and asking for help."
	body = {"Each key opens the chat input (or a prompt, where there is no row for it) for that kind of line and focuses it. Press Enter to send, Escape to back out. What you can type once it is open is on the \[\[game/chat/talking|Talking]] page.

| Action | Keys | What it does |
|---|---|---|
| Say | T, F3 | Speak aloud, so everyone who can hear you does. |
| Emote | 5, F4 | Describe what your character does, shown after your name. |
| Subtle emote | 6 | The same, shown only to people on the tiles next to you (and your pred or prey). |
| Whisper | Y, CTRL+Y | Speak quietly. |
| OOC | F2 | Talk out of character to everyone on the server. |
| LOOC | none | Local OOC: out of character, seen only by those who can see you. |
| Radio | none | Speak on the radio. Start with ; for the common channel or with a department key (see \[\[game/chat/radio|Radio prefixes]]). |
| Admin help | F1 | Ask staff for help: choose the kind of help, then type your request. |

> \[!info] OOC and LOOC are for the players, not the characters. Anything said there is not something your character knows.
"}

/datum/wiki_page/game/controls_combat
	id = "game/controls/combat"
	title = "Combat"
	path = "Game/Controls"
	summary = "Combat mode, and the Disarm and Grab keys."
	body = {"Combat mode decides what a click means. With it on, hostile interactions win a click and attacks take their harm branch; with it off, helpful and neutral interactions win. Disarm and Grab are held like modifiers: while one is down, your clicks, bumps and struggles are disarms or grabs, and letting go clears it.

| Action | Keys | What it does |
|---|---|---|
| Combat mode off | 1, CTRL+1 (humans) | Turn combat mode off. |
| Disarm (hold) | 2, CTRL+2 (humans) | Hold to make clicks, bumps and struggles disarms. |
| Grab (hold) | 3, CTRL+3 (humans) | Hold to make clicks, bumps and struggles grabs. |
| Combat mode on | 4, CTRL+4 (humans) | Turn combat mode on. |
| Toggle combat mode | F, CTRL+F (cyborgs also 4, CTRL+4) | Flip between on and off. |
| Toggle combat mode (second key) | INSERT, G, CTRL+G | A second set of keys for the same flip. |

> \[!warning] Cyborgs use 1, 2 and 3 for \[\[game/controls/robot|their modules]], not for combat mode.
"}

/datum/wiki_page/game/controls_targeting
	id = "game/controls/targeting"
	title = "Targeting"
	path = "Game/Controls"
	summary = "Choosing which part of the body you aim at."
	body = {"The number pad picks the body zone your attacks, injections and treatments go to, the same as clicking the body doll on the screen. On a keyboard without a number pad, click the doll or bind other keys in the hotkeys window.

| Action | Keys | What it does |
|---|---|---|
| Target right leg | NUMPAD1 | The right leg; press again for the right foot. |
| Target groin | NUMPAD2 | The groin. |
| Target left leg | NUMPAD3 | The left leg; press again for the left foot. |
| Target right arm | NUMPAD4 | The right arm; press again for the right hand. |
| Target chest | NUMPAD5 | The chest. |
| Target left arm | NUMPAD6 | The left arm; press again for the left hand. |
| Target head, eyes, mouth | NUMPAD8 | The head; press again for the eyes, then the mouth, then back to the head. |
"}

/datum/wiki_page/game/controls_items
	id = "game/controls/items"
	title = "Items"
	path = "Game/Controls"
	summary = "Quick equip, holster and aiming a gun."
	body = {"| Action | Keys | What it does |
|---|---|---|
| Quick equip | none | Put the item in your hand where it belongs: a worn suit on your body, a belt on your belt, and so on. |
| Holster | H, CTRL+H (humans) | Holster or draw the sidearm kept in your uniform's holster. |
| Toggle gun aiming mode | J, CTRL+J | Begin or stop aiming. |
"}

/datum/wiki_page/game/controls_robot
	id = "game/controls/robot"
	title = "Robot"
	path = "Game/Controls"
	summary = "The module keys a cyborg has."
	body = {"Only cyborgs use these. A cyborg also uses every key on the \[\[game/controls/movement|Movement]], \[\[game/controls/communication|Communication]], \[\[game/controls/targeting|Targeting]] and \[\[game/controls/client|Client]] pages, and the keys marked for it on the others.

| Action | Keys | What it does |
|---|---|---|
| Module 1 | 1, CTRL+1 | Select or put away the first module. |
| Module 2 | 2, CTRL+2 | The second module. |
| Module 3 | 3, CTRL+3 | The third module. |
| Unequip module | Q, CTRL+Q | Put away the module you are holding. |
| Use held module | CTRL+Z | Use the module you are holding. It knows about multibelts. |
"}

/datum/wiki_page/game/controls_interaction
	id = "game/controls/interaction"
	title = "Interaction"
	path = "Game/Controls"
	summary = "Keys for each kind of interaction. None are bound until you bind them."
	body = {"Every kind of interaction can be given a key. Pressing it runs that kind of interaction on the thing under your cursor, or the thing in front of you when the cursor is on nothing. They are all unbound until you choose a key in the hotkeys window; each appears there as the kind's name followed by "(hovered or in front)".

| Kind | What it does |
|---|---|
| Toggle | Turn it on or off. |
| Open | Open or close it. |
| Eject | Take out what it holds. |
| Insert | Put something into it. |
| Lock | Lock or unlock it. |
| Configure | Change its settings. |
| Repair | Repair it. |
| Maintain | Maintain it. |
| Attack | Attack it. |

> \[!info] A plain right click can also be bound to the Alternate action. Set it in the hotkeys window.
"}

/datum/wiki_page/game/controls_client
	id = "game/controls/client"
	title = "Client"
	path = "Game/Controls"
	summary = "Escape, screenshots, the HUD and your view."
	body = {"Keys for the game window itself, not for your character.

| Action | Keys | What it does |
|---|---|---|
| Escape menu | ESCAPE | Cancel what you are doing (aiming, throw mode, a menu), otherwise open or close the \[\[game/interface/escape-menu|escape menu]]. |
| Swallow Tab | TAB | Does nothing. It stops Tab from leaving hotkey mode, so leave it bound. |
| Client options | CTRL+SHIFT+F1 | Open BYOND's own client options. |
| Screenshot (quick save) | F2 | Save a screenshot at once. |
| Screenshot (save as) | SHIFT+F2 | Save a screenshot, asking where. |
| Toggle HUD | F12 | Hide or show the on-screen interface. |
| Look up a level | CTRL+SHIFT+ADD | Look at the level above you. ADD is the + on the number pad. |
| Look down a level | CTRL+SHIFT+SUBTRACT | Look at the level below you. SUBTRACT is the - on the number pad. |
| Spin the view clockwise | none | Turn your view of the map clockwise. |
| Spin the view counter-clockwise | none | Turn it the other way. |
"}

/datum/wiki_page/game/controls_abilities
	id = "game/controls/abilities"
	title = "Abilities"
	path = "Game/Controls"
	summary = "Hotkeys for the abilities you have."
	body = {"Abilities are listed in your Abilities tab. Two kinds of key reach them.

: Slot keys | ALT+1 to ALT+9. Slot N uses the Nth ability in your Abilities tab that allows a hotkey. Plain digits are taken by combat mode, emotes and cyborg modules, so the slot keys use ALT. Rebind them in the hotkeys window.
: Named abilities | Each ability that allows a hotkey has its own row in the hotkeys window, unbound until you give it a key. It is listed by the ability's name.

Pressing a key never forces an ability: whether it is usable right now (granted to you, in the right state, affordable) is checked when you press it, the same as using it from the tab.
"}

// ---- Interface ----

/datum/wiki_page/game/interface_escape_menu
	id = "game/interface/escape-menu"
	title = "The escape menu"
	path = "Game/Interface"
	summary = "What Escape opens, button by button."
	body = {"Press Escape when nothing is waiting to be cancelled. If you are aiming at someone, in gun aiming mode, in throw mode, or placing something as an admin, Escape cancels that first, in that order, and the menu opens on the next press. A focused window or the chat input never sends Escape to the map: it keeps the key and closes itself.

Every button closes the menu and opens its window in front. The menu holds navigation and session actions only; every setting lives in Game options, so nothing is in two places.

## Game

| Button | What it opens |
|---|---|
| Game options | The preferences window on its Game preferences tab: every game setting. |
| Character setup | The preferences window on its character tab: your character, with a live preview. |
| Hotkeys | The keybinding editor: every key by category, with the profile to use (humans and cyborgs have their own defaults), reset buttons and the right-click binding. |

## Help

| Button | What it opens |
|---|---|
| Wiki | This wiki. |
| Admin help | A prompt asking what kind of help you need (adminhelp, mentorhelp and the like), then what to say. |

## Session

The available actions depend on whether you are alive, dead or observing.

| Button | What it does |
|---|---|
| Ghost | Leave your body and become a ghost. It asks you to confirm first. A living character that ghosts cannot return to the body, and ghosting outside cryo is logged for the admins. |
| OOC Escape | The way out when a situation is stuck or its player has gone: it gets you out of a belly, a cyborg sleeper, a capture crystal, an item you were turned into, a body you were transformed into, or a microwave. Several of these are logged for the admins. |

| Quit round | As a ghost, confirm that you want to give up your job for this round. |
| Leave to lobby | Return to the main menu when dead or observing. |

## Resume and Disconnect

| Button | What it does |
|---|---|
| Resume | Close the menu and go back to playing. |
| Disconnect | Leave the server. It asks "Disconnect from the server?" and does nothing until you answer. |
"}

// ---- Chat ----

/datum/wiki_page/game/chat_talking
	id = "game/chat/talking"
	title = "Talking and emoting"
	path = "Game/Chat"
	summary = "Say, whisper, emote, subtle and OOC, and the symbols you can start a line with."
	body = {"Open the chat input row with a key from the \[\[game/controls/communication|Communication]] page, type, and press Enter. The first characters of a line change what it does.

## What a line can start with

| Start | What it does |
|---|---|
| (nothing) | Say it aloud in your default language. |
| ; | Say it on your headset's common channel. |
| :h  .h  and the other department keys | Say it on that channel instead. The full list is on \[\[game/chat/radio|Radio prefixes]]. |
| ,0  ,1 and the like | Say the words that follow in another language. See \[\[game/chat/languages|Languages]]. |
| * | Run a named emote by its name instead of speaking. |
| ^ | An emote of your own words, shown to those who can see you. |

## The talking verbs

| Verb | Keys | What it does |
|---|---|---|
| Say | T, F3 | Speak aloud. A line that ends in ! or ? is said, shouted or asked to match. |
| Whisper | Y, CTRL+Y | Speak quietly. People nearby hear you, those a little further off hear scrambled words, and onlookers see you whisper something. |
| Emote (Me) | 5, F4 | Write what you do; it is shown after your name. A character who is muffled or on autowhisper emotes subtly instead. |
| Subtle | 6 | An emote seen only by people on the tiles next to you (and your pred or prey). |
| OOC | F2 | Out of character, to the whole server. Guests cannot use it, and it can be muted by the server or an admin. |
| LOOC | none | Local OOC, seen only by those who can see you. |

> \[!info] If you cannot speak (muzzled, or too short of breath) a say line will not send, and the game tells you why.
"}

/datum/wiki_page/game/chat_formatting
	id = "game/chat/formatting"
	title = "Text formatting"
	path = "Game/Chat"
	summary = "Markers that make words bold, italic or underlined."
	body = {"Put a marker on both sides of the words to style them in what you say, emote or write in your notes. The chat input shows the result while you type.

- A plus sign on both sides makes words bold: +watch out+ shows as bold text.
- A vertical bar on both sides makes them italic: |that was close| shows in italics.
- An underscore on both sides underlines them: _read the label_ shows underlined.

> \[!tip] In flavour text, two vertical bars together hide a spoiler.
"}

/datum/wiki_page/game/chat_radio
	id = "game/chat/radio"
	title = "Radio prefixes"
	path = "Game/Chat"
	summary = "What to type before a message to send it down a channel."
	body = {"Start a line with a prefix to send it to one channel instead of out loud. A colon or a full stop both work (:h and .h are the same), and a capital letter means the same as a small one. ; on its own sends to the headset's common channel. Whisper is in the list: :w says the rest quietly.

| Prefix | Goes to |
|---|---|
| ; | Your headset's common channel |
| :r | Right ear |
| :l | Left ear |
| :i | Intercom |
| :h | Your own department's channel |
| :c | Command |
| :n | Science |
| :m | Medical |
| :e | Engineering |
| :s | Security |
| :u | Supply |
| :v | Service |
| :y | Exploration |
| :p | AI private |
| :k | Response team |
| :t | Mercenary |
| :x | Raider |
| :a | Talon |
| :g | Casino |
| :w | Whisper (quietly) |
| :+ | The radio's special functions |

> \[!info] The radio you use has to carry the channel for it to be heard there.
"}

/datum/wiki_page/game/chat_languages
	id = "game/chat/languages"
	title = "Languages"
	path = "Game/Chat"
	summary = "Speaking a language other than your default."
	body = {"Your character speaks its default language unless you say otherwise. To say something in another language, type its prefix before the words. A prefix is a comma and the language's key, so Galactic Common is ,0 and the rest each have a key of their own.

The prefix applies until the line ends or you switch again, so you can change language in the middle of a line.

: Your languages | Character setup, in the language editor: which you know, which is your default and which prefix each one uses.
: Rebinding | A prefix is 2 to 4 characters. It cannot look like a word, a radio key (; : .), a say mode (! * ^) or formatting (+ | _). A language you gave a new prefix no longer answers to its old one.
: Shortcuts | In the chat input, Ctrl and a number picks the language in that position among those you can speak, shown in the preview.
"}
