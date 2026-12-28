# Privacy policy

Last Harvest is free, and I'd like to know how people play it: how long, where they got it, and where nights end. The free builds send a few anonymous play stats so I can see that and make the game better. This page says what they send and how to turn them off, and what [playing online](#playing-online) shows to other players and to my servers.

## What play stats never include

- Nothing that names you: no account, name, email or contact list.
- No ID for you or your device that lasts. Every launch makes a new random ID, kept only in memory, so two launches can't be tied together.
- No IP address. The stats server doesn't store the address a report came from.
- Nothing is sold, shared for advertising, or used to track you outside the game.

## What is sent

Every report carries:

- the game's version, and your operating system and CPU type (for example `windows-x86_64`);
- the channel the copy came from (the website, itch.io, GitHub, Steam or Android) and its platform (for example `itch-web`);
- a random ID for this launch, made fresh each time the game starts and never saved, so one session's reports can be read together.

The reports themselves:

| Report | When | What it holds |
|---|---|---|
| First use | once, the first time stats are on | nothing more |
| Launch | each time the game starts | how many times this copy has launched, and its total play time |
| Play time | every 5 minutes of play | the total play time so far |
| Exit | when you quit from the menu, a phone puts the game away, or you leave or close the web page | how long this launch was played, the launch count and the total play time |
| Night ended | each time a night ends | difficulty, whether you won, how long the night lasted, kills, level reached, damage per second, whether you took a level breaker, and the powerups you ended with, with the damage, kills and time held of each; the character and map you played; whether it was a normal, daily, same-screen or online night and how many people played; whether your own mods or files may have changed it; also a random ID for that night |
| Fell | with the night's end, for each player who fell | what brought them down, and how far into the night |
| Cards | with the night's end, for each powerup you were offered | how many times it came up, how many times it was taken, and the level it was first taken at |
| Note | only when you write one from the pause menu and pick Send | the words you wrote (up to 280 characters) and any tags you picked, with the difficulty, character, map and how far into the night you were |
| Crash | after the game crashes | the error message and the steps in the game's code that led to it; an error message can contain the name of a folder on your device |

Characters, maps, enemies and powerups that you or a mod made are sent only as "custom", never by name. A night played with others is sent once, by the player hosting it, and covers everyone in it.

I read notes exactly as you wrote them, so please don't put your name or anything private in one. A note is kept for about three months, like every other report.

Play time is sent rounded to the nearest minute. The exact time, the launch count and the total stay in a file next to your save and are deleted when you turn stats off. In a browser nothing is kept between visits, so each visit starts from zero.

Store builds (Steam and others) ask before they send any play stats.

## Turn it off

The first launch shows a notice that play stats are on. Uncheck **Share play stats** there before you pick **OK**, or later go to **Settings** and turn off **Share play stats**. Turning it off stops sending at once and deletes any reports that haven't gone out yet. Turn it back on in the same place.

## Where it goes

Reports go to a small server I run on Cloudflare Workers and are stored in Cloudflare's Workers Analytics Engine, which keeps them for about three months. Only I can read them. Each report is stored on its own, with its random IDs, and I look at them as totals, such as how many people played this week by channel, or how long a typical session lasts.

## Playing online

Online play is separate from play stats, and turning play stats off doesn't change it. It starts only when you host or join a night.

- **Other players see your IP address.** Players' devices connect straight to each other, so every device in your room learns your IP address, and yours learns theirs. Share a room code only with people you're happy to share that with.
- **The relay** is a small server I run that introduces the devices in a room to each other. It sees your IP address and the room code. It counts connections from each address to stop abuse, and when it refuses an address for making too many, it writes that address to its log.
- **A second server I run** passes the game's traffic along when two devices can't connect directly. Your game contacts it whenever it connects to another player through my relay, so it sees your IP address even when it isn't needed. The traffic it passes along is encrypted, and it can't read it.
- **What the devices send each other** is the game's version, the ID of the farmer card you play, the names of your mod packs, and what happens in the night. There is no chat, and the game never asks for your name.
- **Host on this network** uses neither server. The game announces itself on your own network so nearby players can find it.
- **Another relay:** if you set one in Settings, whoever runs it sees what my relay would.

## Websites and downloads

GitHub hosts the game's website and downloads, and itch.io hosts its own copy. Like any website, they see your IP address when you open or download the game. Some builds also fetch the game's data file from GitHub when they first run.

## Questions

Open an issue on [GitHub](https://github.com/KyleJamesWalker/last-harvest/issues). If this policy changes, the change shows in this file's history.
