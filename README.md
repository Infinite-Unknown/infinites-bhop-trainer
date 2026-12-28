<div align="center">

<img src="media/icon.png" width="128" alt="Bhop icon: bunny ears on a space bar">

# Infinite's Bhop Trainer

**Auto hop, auto strafe and counter strafe for Roblox on Mac. And it teaches you how to do it all yourself.**

Free, open source, high performance, no memory leaks. A native macOS app written in Rust.

[![License: MIT](https://img.shields.io/badge/license-MIT-4c7dff)](LICENSE)
![macOS 14+](https://img.shields.io/badge/macOS-14%2B-222)
![Rust](https://img.shields.io/badge/made%20with-Rust-d9623b)
[![Stars](https://img.shields.io/github/stars/Infinite-Unknown/infinites-bhop-trainer?color=ffc857)](https://github.com/Infinite-Unknown/infinites-bhop-trainer/stargazers)

<img src="media/strafe.gif" width="720" alt="Bhop hopping and air strafing. An overlay shows the keys it presses, the speed going up, and which way you fly while you look around">

**[⬇ Download for Mac](https://github.com/Infinite-Unknown/infinites-bhop-trainer/releases/latest)**  |  **[▶ Watch the video (40 seconds)](media/showcase.mp4)**

<sub>Recorded in a small test world with Counter-Strike's movement, not in Roblox.</sub>

</div>

## What it does

Infinite's Bhop Trainer (the app is simply called **Bhop**) is a bunny hop and air strafe macro for Roblox on macOS, with a trainer built in.

- **Auto hop (auto bhop).** Hold Space and it jumps for you, again and again. Slow, normal, fast or your own timing. Add your own buttons, like Mouse 4, each on hold or toggle.
- **Auto strafe.** Hold an arrow key while you hop. Bhop swings the screen and presses the right W, A, S and D, and you only aim. Want to move the mouse yourself? Then it just matches the keys to your mouse.
- **Keeps your speed when you change direction.** It remembers which way you are really flying, so it avoids the keys that work as a brake.
- **Shows the keys on top of the game.** See every key, click and turn. A line on the bar shows how fast you can turn before it slows you down.
- **Shows where you really go.** In the air you can look one way and fly another. A dial shows your real direction, and a counter shows your speed. You can turn each one off.
- **Counter strafes for shooters.** After each click it tells you if you stood still, or if you were too early or too late. It can also stop you by itself, when you let go of a key or right before you shoot.
- **Teaches you.** Six short lessons for beginners, moves that change direction in all 8 ways, and four lessons about shooting.

<div align="center">
<img src="media/direction.png" width="720" alt="The direction dial and speed counter: running straight, flying one way while looking another, and standing still">
</div>

On the dial, up is where you look, and the arrow is where you really move. A speed of 100 is normal running. Bhop can't see inside the game, so both are a good guess from your keys and mouse. Walls, slopes and bad landings make them less exact.

## Learn to bhop

<div align="center">
<img src="media/learn.gif" width="720" alt="A lesson: get ready, do the move, a mistake gets a red ring, start over, good">
</div>

1. Press <kbd>[</kbd> in the game and watch the move.
2. Hold Space to get ready, then do it yourself, as slowly as you like.
3. A mistake gets a red ring and tells you what went wrong. Start over and try again.

Use **Auto hop** to practice only the strafes, or **Manual hop** to time every jump yourself.

## Counter strafe: stop, then shoot

<div align="center">
<img src="media/shots.png" width="720" alt="The shot check: a good shot, a shot that was too early, and one that was too late">
</div>

In most shooters your bullets only go where you aim while you stand still. Letting go of the key is slow, because you slide. Tap the opposite key for a moment, and you stop more than twice as fast. That is a counter strafe.

- **Check my shots** says after every click how it went, and what to do better.
- **Learn → Shooting** shows you the move, and then it is your turn.
- **Stop when I let go** taps the opposite key for you. It taps shorter when you are slower.
- **Stop when I shoot** holds your click back until you stand, which is about 80 ms from a full run. Your own keys always win.

It all works with the same guess of your speed, made with Counter-Strike's numbers. If Bhop says good but you miss, move the **Stop** slider up. All of this is in the **Shoot** tab, and it is off until you turn it on.

## Fast, light and out of your way

| Test | Result |
| --- | --- |
| **Memory** | About 50 MB, and it stays there. No memory leaks. |
| **CPU while playing** | About 6% of one core, with auto hop, auto strafe and the overlay all on. The direction dial and speed counter add about 2%. |
| **CPU at rest** | 0% |
| **Reaction time** | About 4 ms from your mouse to the key |
| **Download** | 0.5 MB |

<sub>Measured on an Apple silicon Mac. Direction and speed with version 0.9.0, the rest with 0.8.0: 70 seconds of nonstop hopping and strafing, 1,364 hops and 9,913 mouse moves. Apple's `leaks` tool finds 14 KB from macOS itself when the app starts, and not one byte more after playing.</sub>

It is made to not get in the way of your game:

- **Clicks go through the overlay**, and it never takes the focus away from Roblox. It works in full screen too.
- **Your mouse always aims.** Auto strafe only adds to it, and gives everything back when you let go.
- **Your clicks go straight to the game.** Only **Stop when I shoot** holds one back, and only while you run.
- **It sleeps when Roblox is not in front.** Your keys work as always in every other app.
- **No stuck keys.** It lets go of everything when you stop, switch apps or quit.

The only keys it takes from the game are the ones you pick for it. While **Stop when I shoot** stops you, it also holds back the movement keys for a moment.

## The app

| Hop | Strafe | Shoot | Visual | Learn |
| :-: | :-: | :-: | :-: | :-: |
| <img src="media/tab-hop.png" width="160" alt="Hop tab: speed, press and gap times, hop buttons"> | <img src="media/tab-strafe.png" width="160" alt="Strafe tab: who moves the screen, strafe keys, angle and swings"> | <img src="media/tab-shoot.png" width="160" alt="Shoot tab: checks your shots, and can stop you with a counter strafe"> | <img src="media/tab-visual.png" width="160" alt="Visual tab: size, colors, mistakes and position of the overlay"> | <img src="media/tab-learn.png" width="160" alt="Learn tab: lessons about hopping and shooting, with a replay"> |

**One config holds everything**, from all the tabs. Make as many as you like in the **Config** tab, give them names, and **export** one to keep it safe or to share it with a friend. **Import** adds it to your list. The overlay's size, color, position and parts can all be changed. Every slider has a small mark at its default, and a button to go back to it.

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
3. For auto strafe, pick **Bhop moves the screen** in the same tab. Otherwise you move the mouse, and Bhop matches the keys to it.
4. Go back to Roblox and hold <kbd>Space</kbd> and an arrow key.

| Key | What it does |
| --- | --- |
| <kbd>Space</kbd> | Hop |
| <kbd>↑</kbd> <kbd>←</kbd> <kbd>↓</kbd> <kbd>→</kbd> | Strafe that way. Two at once for 45° |
| <kbd>[</kbd> | Start or stop a lesson |
| <kbd>]</kbd> | Next lesson |

You can change all of them, and Space can be turned off.

**Does your game already hop while you hold Space?** Turn off the Space switch in the Hop tab. The strafing still works.

## Questions

### How do I auto bhop in Roblox on a Mac?

[Download Bhop](https://github.com/Infinite-Unknown/infinites-bhop-trainer/releases/latest), turn it on in Accessibility, and hold Space in Roblox. It keeps jumping until you let go.

### Is there an auto strafe for Roblox on Mac?

Yes, this one. Pick **Bhop moves the screen** in the Strafe tab, then hold Space and an arrow key. It air strafes that way for you. You can set how far and how often it swings, and a natural look makes every swing a little different.

### Is it like an AutoHotkey bhop script?

It does the same job, but AutoHotkey only runs on Windows. Bhop is a real Mac app, so there is no script to set up.

### Is there a speed counter for Roblox bhop?

Yes. It is under the direction dial, and 100 is normal running. It is a guess, so it will not match the number your game shows.

### Is there an auto counter strafe for Roblox on Mac?

Yes. Turn on **Stop when I let go** or **Stop when I shoot** in the Shoot tab. To get good at it yourself, turn on **Check my shots** and go to **Learn**, then **Shooting**.

### Can I share my bhop config with a friend?

Yes. Click **Export** in the Config tab and send them the file. They click **Import**, and then **Measure** in the Strafe tab, because every mouse is different.

### How do I learn to bunny hop and air strafe?

Open the **Learn** tab. It starts with what bhop is, then shows each move, lets you try it, and points out your mistakes. Turn auto hop off in the lessons to practice the timing too.

### Does it slow down my game or leak memory?

It uses 6 to 8% of one core while you play, nothing at rest, and its memory does not grow. [See the numbers](#fast-light-and-out-of-your-way).

### Can I get banned for it?

Maybe. It depends on the game, so read [Play fair](#play-fair) first.

### Does it work on Windows, or in other games?

It is Mac only. It is made for Roblox, but you can point it at another app (see [How it works](#how-it-works)).

## How it works

In the air, you only get faster by pushing at a right angle to the way you fly, on the side you are turning to. Push even a bit backwards and you brake, hard. In our test world, going from forward to left with the usual keys dropped the speed from 387 to 32. Bhop follows the real flight direction and picks keys that do not brake, so it stayed at 386.

| File | What is in it |
| --- | --- |
| [`hop.rs`](bhop-rs/src/hop.rs) | When to hop, and what every key means |
| [`strafe.rs`](bhop-rs/src/strafe.rs) | Which keys to press, and changing direction |
| [`swing.rs`](bhop-rs/src/swing.rs) | Moving the screen like a hand would |
| [`flight.rs`](bhop-rs/src/flight.rs) | Guessing how fast you can turn |
| [`course.rs`](bhop-rs/src/course.rs) | Guessing which way you really move, and how fast |
| [`shoot.rs`](bhop-rs/src/shoot.rs) | Checking shots, and stopping with a counter strafe |
| [`learn.rs`](bhop-rs/src/learn.rs), [`coach.rs`](bhop-rs/src/coach.rs) | The lessons, and checking what you do |
| [`keys.rs`](bhop-rs/src/keys.rs) | Reading and sending keys on macOS |
| [`window.rs`](bhop-rs/src/window.rs), [`overlay.rs`](bhop-rs/src/overlay.rs) | The window and the overlay |

The logic has no macOS code in it, so it is easy to test. The tests fly through a small copy of Counter-Strike's air physics in every direction:

```bash
cd bhop-rs && cargo test
```

To try it with another app, pass its bundle ID: `Bhop.app/Contents/MacOS/Bhop com.example.game`

## Play fair

Bhop presses keys and moves the mouse for you. Many bhop games do not allow that, above all on leaderboards, and you can get banned. Some shooters also kick or ban for automatic counter strafes. The shot check only watches, and presses nothing. Check the rules of your game first. Bhop does not try to hide from anti-cheat, and you use it at your own risk.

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
