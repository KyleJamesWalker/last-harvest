# Privacy policy: play stats

Last Harvest is free, and I'd like to know how people play it: how long, where they got it, and where nights end. The free builds send a few anonymous play stats so I can see that and make the game better. This page says what they send and how to turn them off.

## What is never sent or kept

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
| Night ended | each time a night ends | difficulty, whether you won, how long the night lasted, kills, level reached, damage per second, and the powerups you ended with; also a random ID for that night |
| Crash | after the game crashes | the error message and where in the game's code it happened |

Play time is sent rounded to the nearest minute. The exact time, the launch count and the total stay in a file next to your save and are deleted when you turn stats off. In a browser nothing is kept between visits, so each visit starts from zero.

Store builds (Steam and others) ask before they send anything.

## Turn it off

The first launch shows a notice that play stats are on. Uncheck **Share play stats** there before you pick **OK**, or later go to **Settings** and turn off **Share play stats**. Turning it off stops sending at once and deletes any reports that haven't gone out yet. Turn it back on in the same place.

## Where it goes

Reports go to a small server I run on Cloudflare Workers and are stored in Cloudflare's Workers Analytics Engine, which keeps them for about three months. Only I can read them, and only as totals, such as how many people played this week by channel, or how long a typical session lasts.

## Questions

Open an issue on [GitHub](https://github.com/KyleJamesWalker/last-harvest/issues). If this policy changes, the change shows in this file's history.
