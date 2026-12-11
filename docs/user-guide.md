# User guide

[← Back to the README](../README.md)

- [Getting around](#getting-around)
- [Reading the tree](#reading-the-tree)
- [Sessions](#sessions)
- [Using things in first person](#using-things-in-first-person)
- [The menu](#the-menu)
- [Decorating the tree](#decorating-the-tree)
- [Lights](#lights)
- [Glasses](#glasses)
- [Cinematic](#cinematic)
- [Keyboard and mouse](#keyboard-and-mouse)
- [Settings](#settings)

## Getting around

There are three ways to see the cabin:

| Mode | What it is like | How to get there |
| --- | --- | --- |
| **First person** | You walk the room at standing height. You use things by walking up to them. | Start here, or press **V** |
| **Free camera** | You float anywhere in the room. Everything is in the menu at the bottom. | Press **V**, or pick it in the menu |
| **Cinematic** | The camera moves on its own between slow, shallow-focus shots of the tree and fire. | Press **C**, or pick it in the menu |

In first person, **click once** to start looking around with the mouse. The pointer disappears while you look. Press **Esc** to get it back.

Neither camera can leave the room. Walls, the chimney, the tree and the furniture all stop you, and you slide along them rather than getting stuck.

## Reading the tree

By default, every running Claude Code session gets a share of the bulbs, spread over the whole tree, and at least one ornament. If you would rather see exactly one light per session, switch to [One light each](#one-light-each).

- **Colour** tells you the project. Every session in the same repository shares a colour, worktrees included. You can change a project's colour in [Settings](#settings).
- **What a bulb does** tells you the state:

| Lights | The session is |
| --- | --- |
| Blink brightly | Waiting for you: it asked a question or needs permission |
| Twinkle | Running |
| Breathe slowly | Monitoring: it is watching something and will wake itself |
| Chase along the string | Doing background work |
| Flicker, reddened | Stopped on an error |
| Glow steadily | Done, ready for your next message |
| Dim | Closed in the last six hours |

The ornaments change shape with state too, so you can read it in a still picture: banded for waiting, snowflake for running, swirl for monitoring and background work, plain glass for done, and matte for closed.

If no sessions are open, the tree glows warm white.

### One light each

In the tree menu, **Sessions on the tree** chooses how sessions use the string:

- **Fill the tree** (the default): every bulb belongs to a session, and sessions repeat until the string is full.
- **One light each**: only your sessions decorate the tree. Each open session hangs one bulb and one ornament, and nothing else goes on the string. With two sessions the tree is nearly bare; with twenty it is full of lights. The star, the garland and any ornaments you hung by hand stay up either way.

In One light each:

- A session **waiting for you blinks fast**: 2.6 flashes a second, below the three-a-second limit for flashing content. It is brighter than any other bulb, so the one that needs you stands out across the room.
- Session bulbs are drawn a little larger and placed where you can see them, on the side of the tree facing the room and pointing outwards.
- Each session keeps its bulb and ornament until it closes, so you can learn where yours are. A new session takes the best free spot.
- **Lights** patterns are switched off, since every bulb shows a session.

## Sessions

Point at a bulb or ornament (with the crosshair in first person, or the pointer in free camera) to see that session's card. While you point at it, its bulbs light up brightly and every other bulb dims, so you can see where it is on the tree.

Click to keep the card open:

![The session card, open over the tree](images/session-card-annotated.jpg)

1. Title and project. The coloured dot is the project's bulb colour.
2. State, and how long it has been in it. A waiting session also shows its question.
3. **Open in Orca** switches Orca to the tab the session is running in. For a closed session it reads **Resume in Orca** and opens a new tab in the same folder. It only appears when Orca is installed.
4. **Open in Terminal** opens the session in Terminal.app. What it does depends on the session:
   - A closed session resumes.
   - A background session attaches, and keeps running when you close the window.
   - A session still running somewhere else opens as a copy (`--fork-session`), so you never have two windows typing into the same conversation. The button says so: **Open a copy in Terminal**.
5. The session's bulbs, lit up.

The **Sessions** list in the menu shows every session grouped by state. Hover a row to light its bulbs; click it to open its card. In free camera the view also flies to its ornament.

## Using things in first person

Walk up to something and look at it. If you can use it, a prompt appears under the crosshair:

![First person, looking at the tree](images/first-person-annotated.jpg)

1. The crosshair.
2. **Hold E** opens that thing's menu. The key fills up while you hold it.
3. **Tap E** does the quick thing, when there is one.

| Walk up to | Tap E | Hold E |
| --- | --- | --- |
| The tree | Tree lights on or off | Tree menu: lights, bulbs, star, garland, ornaments, sessions |
| The fireplace | Light or put out the fire | Fire, stone or brick, crackle volume |
| A window | | Time of day, weather, northern lights |
| The front door | | Bring something in: furniture, rugs, lamps, decorations |
| The switch by the door | All lamps on or off | Every light in the room, one switch each |
| A lamp or candle | Switch it on or off | Colour, turn, move, remove |
| Anything else you placed | | Colour, turn, move, remove |

Press **E** or **Esc** to close a menu and go back to looking around.

**Moving things.** Hold E on an item and choose **Pick it up and move it**. Point where it should go and click. Press **R** to turn it as you go, and **Esc** to put it back where it was. New things from the door work the same way. Small things settle on tables, the mantel and the hearth; wall things hang on walls.

## The menu

Press **Esc** to show or hide the menu at the bottom. If a card, menu or placement is open, Esc closes that first.

![The menu at the bottom of the screen, with the Sessions list open](images/free-camera-annotated.jpg)

1. **First person** and **Free camera**: switch how you get around.
2. **Cinematic**: start the camera reel.
3. Panels. In free camera you get Sessions, Decorate, Time & weather and Lights. In first person only Sessions is here; the rest are where they belong in the room.
4. **Quit** closes the app. Your room is already saved.
5. The open panel, here the session list.
6. The tree. In free camera you can point at it directly.

**Fire** and **Sound** switches sit next to **Settings**. Fire is only in the menu in free camera; in first person, walk to the fireplace.

## Decorating the tree

Hold E at the tree, or open **Decorate → Tree** in free camera:

![The tree menu](images/tree-menu-annotated.jpg)

1. **Sessions on the tree**: **Fill the tree** or **One light each**. See [One light each](#one-light-each).
2. **Lights**, the pattern of the bulbs:
   - **Sessions**: each bulb shows its session, as described above.
   - **White**: warm white, steady.
   - **Multicolor**: classic red, green, blue, amber and pink, steady.
   - **Fade**: colours swell and fade in slow waves.
   - **Blink**: alternate bulbs blink on and off.
   - **Twinkle**: bulbs sparkle at random.

   In every pattern except Sessions, the ornaments still show your sessions, and pointing at one still lights up its bulbs.
3. **Bulbs**, the kind of bulb on the string:
   - **Glass incandescent**: faceted coloured glass around a hot, warm filament.
   - **Glass LED**: the same glass, with purer colour and a sharp point of light.
   - **Large bulbs**: big painted ceramic bulbs that glow evenly.
   - **Small bulbs**: mini lights.
   - **Glass bulbs**: clear globes with a visible filament.
   - **Frosted bulbs**: frosted globes with a soft, even glow.
4. **Star**: Moravian star, glowing star, crystal snowflake, velvet bow, or none.
5. **Garland**: gold beads, popcorn and cranberry, tartan ribbon, tinsel, or none.
6. **Ornaments around your sessions**: the decorative set that fills the rest of the tree.
7. **Hang one yourself**: pick a shape and a colour, then click a branch to hang it. Click it again to take it down.

## Lights

Every light in the room has its own switch. Reach them from the **switch by the front door** in first person, or **Lights** in the free camera menu:

![The Lights panel](images/lights-annotated.jpg)

1. The tree's string and the fire.
2. Each lamp, candle and lit garland, with where it is ("on the mantel, left", "by the plaid sofa"). Hover a row to outline that light in the room.
3. **All on** and **All off**.
4. **Lights** in the free camera menu.

In first person you can also tap E on any lamp or candle to switch it.

## Glasses

In first person, press **Q** to take your glasses off. A hand comes up, takes them by the temple, and lowers them out of sight. Press Q again to put them back on.

![Taking the glasses off](images/glasses-coming-off-annotated.jpg)

1. The hand, holding the glasses by the temple.
2. Through a lens the room is still sharp. Around the glasses, it is not.

Without glasses, you see the room the way an eye with astigmatism does:

| With glasses | Without |
| --- | --- |
| ![The room in focus](images/glasses-on-small.jpg) | ![The same view, blurred, with lights smeared into streaks](images/glasses-off-small.jpg) |

- **Blur depends on distance.** Your eye still focuses on what is under the crosshair, so things up close are sharper and the far side of the room is softer.
- **Blur is stretched one way.** Astigmatism focuses one direction more strongly than the other, so the blur is an ellipse, not a circle.
- **Lights streak.** Bulbs and candle flames smear into short streaks, each with a faint second copy beside it, the way they do at night without your glasses.

You can choose the hand's skin tone in [Settings](#settings).

## Cinematic

Press **C** to let the camera take over. It cycles through ten shots: a focus pull from the cocoa to the tree, a slide past the ornaments, a crane up to the star, the fire with the tree as a field of bokeh, and more. Shots fade through black from one to the next.

![A shot from the cinematic reel: the tree out of focus as discs of coloured light](images/cinematic.jpg)

Press **→** or **Space** for the next shot. Press **Esc** or **C** to stop.

## Keyboard and mouse

### First person

| Key | Does |
| --- | --- |
| Click | Start looking around; click a bulb or ornament to open its session |
| Mouse | Look around |
| W A S D, or the arrow keys | Walk |
| Shift | Walk faster |
| E | Tap for the quick action, hold for the menu |
| Q | Glasses off and on |
| R | Turn the item you are placing |
| V | Switch to free camera |
| C | Cinematic |
| M | Sound on or off |
| H | Hide everything on screen |
| Esc | Back out of what is open, or show and hide the menu |

### Free camera

| Key | Does |
| --- | --- |
| Drag | Look around the point you are facing |
| Right-drag, or Shift-drag | Slide |
| Scroll, or pinch | Zoom |
| W A S D, or the arrow keys | Fly |
| E and Q | Up and down |
| Double-click | Fly closer to what you clicked |
| Click a light | Open its session |
| F | Fire on or off |
| R | Turn the selected or placed item |
| Delete | Remove the selected item |
| Cmd+Z | Undo a decorating change |
| V | Switch to first person |
| C | Cinematic |
| M | Sound on or off |
| H | Hide everything on screen |
| Esc | Back out of what is open, or show and hide the menu |

### Cinematic

| Key | Does |
| --- | --- |
| → or Space | Next shot |
| Esc or C | Stop |

### Anywhere

| Key | Does |
| --- | --- |
| F11 | Full screen |
| Cmd+Q | Quit |

## Settings

Open **Settings** from the menu:

- **Sound** and its volume: fire crackle, and sounds that follow the weather. Heavy snow brings wind and snow tapping on the roof, light snow a gentler wind and fewer taps, overcast a muted breeze, and a clear sky is quiet.
- **Soft focus while exploring**: shallow depth of field in free camera.
- **Head bob while walking**: turn it off if motion bothers you.
- **Hands**: the skin tone of the hand that takes your glasses off.
- **Keep recently closed sessions, dimmed**: show sessions closed in the last six hours.
- **Show made-up sessions**: hide your real work, for screen sharing.
- **Picture**: **Auto** holds 60 frames a second by adjusting resolution. **Cooler** uses less power. **Sharper** always renders at full size.
- **Project lights**: pick a colour for each project.
- **Restore the original room**: put everything back as it started. Undo brings your room back.

The app remembers everything between launches: your room, the tree, the weather, the time of day, the camera mode and your settings.
