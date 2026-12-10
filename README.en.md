[فارسی](README.md)

<p align="center"><img src="assets/logo.png" alt="SohBat" width="520"></p>

# SohBat — Desktop

The desktop client for **SohBat**, a Persian-first voice chat app for gaming.
Closing or minimizing the window does not end the call; the app hides to the
system tray and voice keeps running in the background.

**Version 0.1** · Installed name: `SohBat` · Windows

## Download

Get the latest build from [Releases](https://github.com/amirlwf/sohbat-desktop/releases):
installer (`setup`) and portable (`portable`).

## How to connect

1. Install and open the app; allow microphone access.
2. Enter the server address; the default is `https://sohbat.dpdns.org`,
   editable on the login screen or in settings.
3. Register or sign in. The first account on a server becomes its admin.
4. The admin creates communities and voice channels and shares invite codes;
   everyone else joins with an invite.
5. Join a voice channel and talk.

Only admins can create communities, channels and invites or manage roles.

## Background voice

- Closing the window hides SohBat to the tray; only Quit fully exits.
- Global `Control+Shift+Space` push-to-talk shortcut.
- Real connection stats: ping, jitter and packet loss.
- Smart local error logging, with no passwords or tokens stored.

## Build from source

```bash
cd apps/web && npm ci && npm run build
cd ../desktop && npm ci && npm start
```

## Related repositories

- [SohBat Android](https://github.com/amirlwf/sohbat-android) — native Android client
- [SohBat](https://github.com/amirlwf/sohbat) — server, panel and one-command installer
