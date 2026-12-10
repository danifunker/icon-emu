# ICON Emulator: setup guide

Run a Unisys ICON or ICON2 school computer, with its original courseware, on your own Mac, Windows or Linux computer.

**What you'll do**

1. Install the ICON Emulator.
2. Copy the disk image for the machine you want.
3. Answer a few questions the first time it starts.
4. Switch the machine on, log in as `student` with the password `password`, and start a game.

Allow about 15 minutes the first time. Nothing has to be installed on the ICON itself: the disks are ready to use.

*Written for ICON Emulator 2.1.0. The pictures are from a Mac; the Windows and Linux apps have the same steps.*

---

## 1. Install the emulator

Open the latest release: **<https://github.com/danifunker/icon-emu/releases/latest>**

| Your computer | Download the file that ends in | Then |
|---|---|---|
| **Mac** (Apple silicon or Intel, macOS 11 or later) | `gui-macos-universal-….dmg` | Open it and drag **ICON Emulator** to Applications |
| **Windows** | `Setup-windows-x64-….exe` | Run it, then open **ICON Emulator** from the Start menu |
| **Windows on ARM** | `Setup-windows-arm64-….exe` | The same |
| **Linux** | `gui-linux-x64-….AppImage` | Make it executable, then run it. There are also `.deb`, `.rpm` and Arch packages |

If Windows says it "protected your PC", choose **More info**, then **Run anyway**.

The ICON's boot ROM is included. The disk images are not: they're given to you separately.

---

## 2. Choose your disk

Each disk image holds a complete system (release 5.00) with its courseware. Pick the machine first, then the disk.

| Machine | Disk image | Size |
|---|---|---|
| **ICON2 network** (a LEXICON fileserver and ICON2s): **recommended** | `courseware-500-lexicon.img` | 256 MB |
| | `courseware-500-lexicon-68mb.img` | 68 MB |
| **Standalone ICON2** (one ICON2 on its own) | `courseware-500-icon2.img` | 256 MB |
| **ICON network** (a LEXICON fileserver and ICONs) | `courseware-500-lexicon.img` | 256 MB |
| | `courseware-500-lexicon-68mb.img` | 68 MB |
| **Solo ICON** (one ICON on its own) | `courseware-500-lexicon-solo.img` | 256 MB |
| | `courseware-500-lexicon-68mb-solo-v4.img` | 68 MB |

> **We recommend the ICON2 network, with `courseware-500-lexicon.img`.** You get the colour ICON2, working from a LEXICON fileserver as it did in a school, and the emulator sets the right memory for you. Go to **section 4A**.

**256 MB or 68 MB?** You use them in exactly the same way. The 256 MB disk has more free space. The 68 MB one is smaller to copy.

**Before you start:**

- Put the image in a folder on your own computer, not on a USB stick or a network drive.
- **Keep a spare copy.** The emulator saves to the image as you work, just as a real hard disk would.
- The disks contain the publishers' software. Please don't post them online.

---

## 3. Using the keyboard and mouse

This is the same for every machine.

| To do this | Do this |
|---|---|
| Type on the ICON | Just type |
| Use the mouse as the ICON's trackball | **Click the ICON's screen.** The first time, choose **Continue** |
| Get your mouse back | **Control+Option** on a Mac, **Ctrl+Alt** on Windows and Linux |
| Press the ICON's ACTION key | The left mouse button, or the **End** key |
| Open something on the ICON's desktop | Double-click it |

**No mouse handy?** On the ICON's desktop, the arrow keys move the pointer too. Games need the mouse.

---

## 4. ICON2

The ICON2 is the later, colour machine. Follow **4A** for an ICON2 with a LEXICON fileserver, **which we recommend**, or **4B** for an ICON2 on its own. Then go on to **4C**.

### 4A. ICON2 network (recommended)

**Set it up**

1. Open **ICON Emulator**. The first time, it shows **Set Up Your Network**. (Any other time, choose **File > New Network…**)

   ![The first launch](images/first-launch.png)

2. Fill it in like this:

   | Field | Choose |
   |---|---|
   | Name | Anything you like, such as `ICON2 Lab` |
   | Kind | **ICON2 network: a LEXICON fileserver and ICON2 workstations** |
   | Workstations | **1 ICON2** |
   | Hard disk | **An existing release 5.00 disk image…**, then **Choose…** and pick `courseware-500-lexicon.img` or `courseware-500-lexicon-68mb.img` |

   ![An ICON2 network, filled in](images/icon2-network-setup.png)

   The memory is set for you.

3. Click **Create**. Your network is listed on the left: a **LEXICON fileserver** and **ICON2 workstation 1**.

   ![The new ICON2 network](images/icon2-network-ready.png)

**Switch it on**

The fileserver always goes first: the ICON2 loads its system from it.

1. Click **LEXICON fileserver**, then **Power On**. Wait for `Login:` at the bottom of its screen, about a minute and a half. **Don't log in here.** Just leave it running.

   ![The fileserver is ready](images/icon2-network-fileserver.png)

2. Click **ICON2 workstation 1**, then **Power On**. Within about two minutes it shows the login screen.

   ![The ICON2 workstation's login screen](images/icon2-network-login.png)

Go on to **4C**.

### 4B. Standalone ICON2

1. In **Set Up Your Network** (or **File > New Network…**), fill in:

   | Field | Choose |
   |---|---|
   | Name | Anything you like, such as `My ICON2` |
   | Kind | **Standalone ICON2: one ICON2 with the Disk card and its own hard disk** |
   | Hard disk | **An existing release 5.00 disk image…**, then **Choose…** and pick `courseware-500-icon2.img` |

   ![A standalone ICON2, filled in](images/icon2-setup.png)

2. Click **Create**, then **Power On**.

   ![The ICON2, ready to switch on](images/icon2-ready.png)

3. Within about two minutes it shows the login screen.

   ![The ICON2's login screen](images/icon2-login.png)

Go on to **4C**.

### 4C. Log in and start a game

1. Wait until the **Login** and **Password** boxes are showing.
2. Type `student` and press **Enter**.
3. Type `password` and press **Enter**. The desktop takes about a minute to load.
4. A welcome message appears. Press **Enter** to close it.

   ![The welcome message](images/icon2-message.png)

5. This is the student's desktop, blue on an ICON2. Click the ICON2's screen to use your mouse, then double-click **Icon-Look Class**.

   ![The student's desktop](images/icon2-desktop.png)

   *You may also see a MATH MAZE item here. That's saved work, not the game.*

6. The class lists all its programs in alphabetical order. To move down **a page at a time**, click in the long bar on the right, below the small green box. About nine clicks bring you to **MATH MAZE**.

   ![The class's programs](images/icon2-class.png)

7. Double-click **MATH MAZE**.

   ![Math Maze in the list](images/icon2-math-maze.png)

8. The game starts in about a minute. Click **CONTINUE**, then go on until you reach the menu and choose **PLAY THE GAME**.

   ![Math Maze has started](images/icon2-game.png)

You're in!

![Math Maze's title screen](images/math-maze-title.png)

**Only on the ICON2:** *Crosscountry Canada* and *Ernie's Big Splash* are MS-DOS programs, and they don't run on the original ICON.

---

## 5. ICON

*Set up the recommended ICON2 in section 4? You're done: skip to section 6.*

The original ICON came in two arrangements. Follow **5A** for a network or **5B** for a single machine, then go on to **5C**.

### 5A. ICON network

**Set it up**

1. Open **ICON Emulator**. The first time, it shows **Set Up Your Network**. (Any other time, choose **File > New Network…**)

2. Fill it in like this:

   | Field | Choose |
   |---|---|
   | Name | Anything you like, such as `ICON Lab` |
   | Kind | **ICON network: a LEXICON fileserver and ICON workstations** |
   | Workstations | **1 ICON** |
   | Hard disk | **An existing disk image…**, then **Choose…** and pick `courseware-500-lexicon.img` or `courseware-500-lexicon-68mb.img` |
   | Memory | **1 MB (CEMCORP upgrade card)** |

   > **Memory must be 1 MB.** It starts out as 512 KB, which is too little for these disks. The form also says "system 4.x" here; our 5.00 disks work just as well.

   ![An ICON network, filled in](images/icon-network-setup.png)

3. Click **Create**. If you can't see the button at the bottom of the window, press **Return**. Your network is listed on the left: a **LEXICON fileserver** and **ICON workstation 1**.

   ![The new network](images/icon-network-ready.png)

**Switch it on**

The fileserver always goes first: the workstation loads its system from it.

1. Click **LEXICON fileserver**, then **Power On**. Wait for `Login:` at the bottom of its screen, about a minute and a half. **Don't log in here.** Just leave it running.

   ![The fileserver is ready](images/icon-network-fileserver.png)

2. Click **ICON workstation 1**, then **Power On**. Within about two minutes it shows boxes for **Login** and **Password**.

   ![The workstation's login screen](images/icon-network-login.png)

Go on to **5C**.

### 5B. Solo ICON

1. In **Set Up Your Network** (or **File > New Network…**), fill in:

   | Field | Choose |
   |---|---|
   | Name | Anything you like, such as `Solo ICON` |
   | Kind | **Solo ICON: one ICON on its own** |
   | Hard disk | **An existing disk image…**, then **Choose…** and pick `courseware-500-lexicon-solo.img` or `courseware-500-lexicon-68mb-solo-v4.img` |
   | Memory | **1 MB (CEMCORP upgrade card)** |

   ![A solo ICON, filled in](images/solo-icon-setup.png)

2. Click **Create**, then **Power On**. Within about two minutes it shows the login screen.

   ![The solo ICON's login screen](images/solo-icon-login.png)

> Use a disk with **solo** in its name here. The others are for a network.

Go on to **5C**.

### 5C. Log in and start a game

1. Wait until the **Login** and **Password** boxes are showing.
2. Type `student` and press **Enter**.
3. Type `password` and press **Enter**. The desktop takes about a minute to load.
4. A welcome message appears. Press **Enter** to close it.

   ![The welcome message](images/icon-message.png)

5. This is the student's desktop. Click the ICON's screen to use your mouse, then double-click **Icon-Look Class**.

   ![The student's desktop](images/icon-desktop.png)

   *You may also see a MATH MAZE item here. That's saved work, not the game.*

6. The class lists all its programs in alphabetical order. To move down **a page at a time**, click in the long bar on the right, below the small white box. About nine clicks bring you to **MATH MAZE**.

   ![The class's programs](images/icon-class.png)

7. Double-click **MATH MAZE**.

   ![Math Maze in the list](images/icon-math-maze.png)

   *The `solo-v4` disk lists both MATH MAZE and MATH MAZE (COLOUR). In the emulator, choose either one.*

8. The game starts in about a minute. Click **CONTINUE**, then go on until you reach the menu and choose **PLAY THE GAME**.

   ![Math Maze has started](images/icon-game.png)

You're in!

![Math Maze's title screen](images/math-maze-title.png)

---

## 6. Switching off

1. Leave the program in its own way, usually **Quit** or **Exit**.
2. On the desktop, click the **door** at the bottom right to log out.
3. Get your mouse back (**Control+Option**, or **Ctrl+Alt**).
4. Click the **power button** at the left of the toolbar. On a network, switch off the workstation first and the fileserver last.

Next time, your machine is already in the list on the left. Just switch it on.

---

## 7. If something goes wrong

| What you see | What to do |
|---|---|
| Your mouse pointer has disappeared | The ICON has it. Press **Control+Option** (Mac) or **Ctrl+Alt** (Windows, Linux) |
| The setup window has no **Create** button | It's below the edge of the window. Press **Return** |
| The workstation says the fileserver "would not respond" | The fileserver wasn't ready. Wait for its `Login:`, then switch the workstation off and on |
| A workstation stays on a blank screen or a watch for more than three minutes | Switch that workstation off and on again. This can happen the first time after the fileserver starts |
| The screen stays plain blue, or the login screen has no ICONIX logo | The memory is probably 512 KB. Switch everything off, open **Properties** (the gear in the toolbar), and set the memory to **1 MB** |
| "Incorrect user id or password" | Press **Enter** and try again, a little slower: the ICON can miss letters typed very fast. Use small letters |
| `student` won't log in at the fileserver | Use the workstation. The fileserver's own screen isn't for students |
| You want to start over | Switch off, then replace the disk image with your spare copy |

---

## Quick reference

| | |
|---|---|
| **Download** | <https://github.com/danifunker/icon-emu/releases/latest> |
| **Recommended setup** | ICON2 network with `courseware-500-lexicon.img` |
| **Login** | `student` |
| **Password** | `password` |
| **Memory** | 1 MB on an ICON; an ICON2 network sets it for you |
| **Order** (networks) | Fileserver first, then the workstation |
| **Free the mouse** | Control+Option (Mac), Ctrl+Alt (Windows, Linux) |
| **Start a game** | Icon-Look Class, then double-click the game |
