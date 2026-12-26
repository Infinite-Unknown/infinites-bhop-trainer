<div align="center">

<img src="media/icon.png" width="128" alt="Bhop icon: bunny ears on a space bar">

# Infinite's Bhop Trainer

**Hop, strafe and actually learn how to bhop. A small Mac app for Roblox, written in Rust.**

The app itself is simply called **Bhop**.

[![License: MIT](https://img.shields.io/badge/license-MIT-4c7dff)](LICENSE)
![macOS 14+](https://img.shields.io/badge/macOS-14%2B-222)
![Rust](https://img.shields.io/badge/made%20with-Rust-d9623b)
[![Stars](https://img.shields.io/github/stars/Infinite-Unknown/infinites-bhop-trainer?color=ffc857)](https://github.com/Infinite-Unknown/infinites-bhop-trainer/stargazers)

<img src="media/strafe.gif" width="720" alt="Bhop hopping and air strafing. An overlay lights up the keys it presses while the speed goes up">

**[⬇ Download for Mac](https://github.com/Infinite-Unknown/infinites-bhop-trainer/releases/latest)**  |  **[▶ Watch the video (35 seconds)](media/showcase.mp4)**

<sub>Recorded in a small test world with Counter-Strike's movement, not in Roblox.</sub>

</div>

## What it does

- **Auto hop.** Hold Space and it taps Space for you. Slow, normal, fast or your own timing. Add your own buttons, like Mouse 4, each on hold or toggle.
- **Air strafe.** Hold an arrow key and it presses the W, A, S and D that match your mouse. Or let it swing the screen for you while you only aim.
- **Keeps your speed when you change direction.** It remembers which way you are really flying, so it avoids the keys that work as a brake.
- **Shows the keys on top of the game.** See every key, click and turn. A line on the bar shows how fast you can turn before it slows you down.
- **Teaches you.** Six short lessons for beginners, plus moves that change direction in all 8 ways.

## Learn to bhop

<div align="center">
<img src="media/learn.gif" width="720" alt="A lesson: get ready, do the move, a mistake gets a red ring, start over, good">
</div>

1. Press <kbd>[</kbd> in the game and watch the move.
2. Hold Space to get ready, then do it yourself, as slowly as you like.
3. A mistake gets a red ring and tells you what went wrong. Start over and try again.

Use **Auto hop** to practice only the strafes, or **Manual hop** to time every jump yourself.

## The app

| Hop | Strafe | Visual | Learn |
| :-: | :-: | :-: | :-: |
| <img src="media/tab-hop.png" width="200" alt="Hop tab: speed, press and gap times, hop buttons"> | <img src="media/tab-strafe.png" width="200" alt="Strafe tab: who moves the screen, strafe keys, angle and swings"> | <img src="media/tab-visual.png" width="200" alt="Visual tab: size, colors, mistakes and position of the overlay"> | <img src="media/tab-learn.png" width="200" alt="Learn tab: simple and advanced lessons with a replay"> |

Save as many configs as you like and give them names. The overlay's size, color, position and parts can all be changed.

## Install

You need a Mac with Apple silicon (M1 or newer) and macOS 14 or newer.

1. Download the zip from the [latest release](https://github.com/Infinite-Unknown/infinites-bhop-trainer/releases/latest) and open it.
2. Move **Bhop** to your Applications folder. Do this first, or macOS may forget the permission in step 4.
3. Open it. macOS stops you the first time, because Apple has not checked this app. Click **Done**, go to System Settings → Privacy & Security, scroll down and click **Open Anyway**.
4. Turn on **Bhop** in System Settings → Privacy & Security → Accessibility.

Bhop needs step 4 to see the keys you hold and to press keys for you. It only acts while Roblox is in front, and it never sends anything over the internet. You don't have to take my word for it: all the code is here, and you can build it yourself.

<details>
<summary><b>Build it yourself</b></summary>
<br>

You need Apple's command line tools (`xcode-select --install`) and [Rust](https://rustup.rs). This should work on Intel Macs too, but nobody has tried it yet.

```bash
git clone https://github.com/Infinite-Unknown/infinites-bhop-trainer.git
cd infinites-bhop-trainer
./bhop-rs/build.sh
open Bhop.app
```

</details>

<details>
<summary><b>Keep the permission after a rebuild</b></summary>
<br>

macOS forgets the permission every time an unsigned app changes. To avoid that, make your own signing key once: open **Keychain Access**, then **Certificate Assistant → Create a Certificate**. Name it `Bhop Signing` and choose **Code Signing** as the type. The build script finds it by that name.

If the switch is on but Bhop still says it is off, reset it and turn it on again:

```bash
tccutil reset Accessibility local.bhop
```

</details>

## First time playing

1. Open the **Strafe** tab and click **Measure**.
2. In Roblox, go to first person or shift lock. Hold <kbd>↑</kbd>, turn one full circle with your mouse, and let go. Bhop now knows your sensitivity, and turns once by itself to show it.
3. Hold <kbd>Space</kbd> and an arrow key.

| Key | What it does |
| --- | --- |
| <kbd>Space</kbd> | Hop |
| <kbd>↑</kbd> <kbd>←</kbd> <kbd>↓</kbd> <kbd>→</kbd> | Strafe that way. Two at once for 45° |
| <kbd>[</kbd> | Start or stop a lesson |
| <kbd>]</kbd> | Next lesson |

You can change all of them, and Space can be turned off.

**Does your game already hop while you hold Space?** Turn off the Space switch in the Hop tab. The strafing still works.

## How it works

In the air, you only get faster by pushing at a right angle to the way you fly, on the side you are turning to. Push even a bit backwards and you brake, hard. In our test world, going from forward to left with the usual keys dropped the speed from 387 to 32. Bhop follows the real flight direction and picks keys that do not brake, so it stayed at 386.

| File | What is in it |
| --- | --- |
| [`hop.rs`](bhop-rs/src/hop.rs) | When to hop, and what every key means |
| [`strafe.rs`](bhop-rs/src/strafe.rs) | Which keys to press, and changing direction |
| [`swing.rs`](bhop-rs/src/swing.rs) | Moving the screen like a hand would |
| [`flight.rs`](bhop-rs/src/flight.rs) | Guessing how fast you can turn |
| [`learn.rs`](bhop-rs/src/learn.rs), [`coach.rs`](bhop-rs/src/coach.rs) | The lessons, and checking what you do |
| [`keys.rs`](bhop-rs/src/keys.rs) | Reading and sending keys on macOS |
| [`window.rs`](bhop-rs/src/window.rs), [`overlay.rs`](bhop-rs/src/overlay.rs) | The window and the overlay |

The logic has no macOS code in it, so it is easy to test. The tests fly through a small copy of Counter-Strike's air physics in every direction:

```bash
cd bhop-rs && cargo test
```

To try it with another app, pass its bundle ID: `Bhop.app/Contents/MacOS/Bhop com.example.game`

## Play fair

Bhop presses keys and moves the mouse for you. Many bhop games do not allow that, above all on leaderboards, and you can get banned. Check the rules of your game first. Bhop does not try to hide from anti-cheat, and you use it at your own risk.

This project has nothing to do with Roblox Corporation or Valve.

## Credit and stars ⭐

Infinite's Bhop Trainer is free and open source. Use it, change it, build on it. Two things:

- **Give credit.** Keep the [license](LICENSE) with the code, and link back to [Infinite's Bhop Trainer](https://github.com/Infinite-Unknown/infinites-bhop-trainer).
- **Drop a star** if it helped you. It helps other people find it too.

Found a bug or have an idea? [Open an issue](https://github.com/Infinite-Unknown/infinites-bhop-trainer/issues).

## Thanks

These guides explained how strafing really works: [KZ-Rush on strafe physics](https://kz-rush.com/en/page/strafe-physics), [QuakeWorld on bunny hopping](https://quakeworld.nu/wiki/Bunnyhop), the [Momentum Mod docs](https://docs.momentum-mod.org/guide/gamemodes/bhop/) and [KiD-TAS](https://github.com/kidfearless/KiD-TAS).

Bhop is built with [objc2](https://github.com/madsmtm/objc2), [core-graphics](https://github.com/servo/core-foundation-rs) and other great Rust packages. All of them and their licenses are in [`Licenses.txt`](bhop-rs/app/Licenses.txt), and inside the app.

## License

[MIT](LICENSE) © [Infinite-Unknown](https://github.com/Infinite-Unknown)
