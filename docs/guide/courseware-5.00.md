# Install courseware and put it on the class menu

**ICON-LOOK · Release 5.00**

There are two jobs. First, install the program on the LEXICON. Then add it to a class so students can see it. If the program is already in the master list, skip to [Add the program to a class](#add-the-program-to-a-class).

We used **Build a Land Bird** from an Ambience load diskette. The installer, class editor and student desktop are all built into release 5.00. You can use the original A2R or IMD file directly in the desktop emulator.

## Prepare the fileserver

### 1. Start the network

With the machines off, make a backup of the hard disk image. Start the **LEXICON** from its hard disk, then turn on the **workstation**. Leave the diskette drive empty until the network has booted.

On a new network or after changing the drives, log in as `root` at the **fileserver console** and run `verify_net`. Answer with a single `y` or `n` without pressing Enter. In the example below, we pressed `y` to update node 1. Keep entries for machines that are just switched off. Wait for **Done**.

![The fileserver has updated node 1 and finished scanning the network.](images/500-courseware-verify.png)

### 2. Insert the courseware diskette

On the computer running the **fileserver**, choose **Insert Diskette…** and select the image. On a shared network, the person hosting the LEXICON does this. Wait for insertion to finish. A2R and IMD images open read-only.

At the fileserver prompt, type `files 2:/` to see what came with the disk. Look for `README`, `READ.ME` or `READ_ME`. For this title, type `type 2:/README`.

**Build a Land Bird only.** For a fresh installation on node 1, the publisher suggests running `2:/mkdirs.node1` first. We did this at the fileserver prompt. It prepares the folders to speed up copying. You still need to install the program.

## Install the program

### 3. Open the master list

Switch to the **workstation**. Log in as an ICON-LOOK administrator and click the bent arrow to close the school message. On the project’s courseware image the administrator is `admin`. Logging in as `root` gives you a command prompt instead.

Double-click **Maintain Master List of Tools and Applications**.

![Site Administration. The first row opens the application list. The third row opens classes later.](images/500-courseware-site.png)

### 4. Click the plus

Wait for the list to fill. Check whether the title is already there. To install a new title, click the **plus** at the bottom left, beside the printer.

![The pointer is on the plus button. Build a Land Bird is absent between Bubble Sort and Business Simulation.](images/500-courseware-plus.png)

### 5. Check the drives and title

Give the drive lists time to load. They took about a minute of emulated time on this network. A single choice may already be highlighted.

**Both drive lists still blank?** Close **Add a new application** with the cross and go back to [Step 1](#1-start-the-network). Run `verify_net` on the LEXICON with the workstations on. Wait for **Done**, then return to the workstation and click the **plus** again.

**Destination drive**, upper left — choose the hard disk. Here it is `[001]1`, drive 1 on fileserver node 1.

**Source diskette drive**, upper right — choose the floppy drive. Here it is `[001]2`.

**Applications available for installation**, below — select **BUILD A LAND BIRD**. Check all three selections, then click the **tick** beside the cross.

![Add a new application. The hard disk, diskette and program are selected. The pointer is on the tick.](images/500-courseware-choose.png)

### 6. Let the copy finish

Leave the diskette in the drive. The **Installing Application** box has no progress counter. This title took roughly 40 minutes of emulated time. The screen below stayed nearly unchanged during the copy.

![Copying from the diskette on drive 2 to the hard disk on drive 1.](images/500-courseware-copying.png)

To check progress from the separate fileserver console, try `files 1:/oess/blb/frames/` once the installer starts copying frames. More files should appear as it works through that folder.

### 7. Confirm the installation

When the copy box disappears, the available titles list may be empty. Click the **cross** to leave the installer. Find the new program in the master list, then eject the diskette. Click the **bent arrow** at the bottom right to return to Site Administration.

![Build a Land Bird now appears under B in the master list.](images/500-courseware-installed.png)

## Add the program to a class

### 8. Choose the class

Double-click **Maintain Master List of Classes**. Click the class once, then click the **triangle** at the bottom. A teacher can also select their class on the teacher desktop and use the triangle.

![Icon-Look Class is highlighted. The triangle between the plus and the dustbin opens the class editor.](images/500-courseware-classes.png)

### 9. Switch from students to applications

The editor opens on the student list. Click the **book** at the top left, between the student and teacher pictures.

![Modify a Class. The pointer is on the book button that switches both lists to applications.](images/500-courseware-book.png)

### 10. Move the title into the class

Find the title on the **right**, under **in the school**. Check the bottom of the list even if the title starts with A or B. On this disk, Build a Land Bird appeared near the end, between Tour of the Universe and Crosscountry Canada.

Click the title once, then click the **left arrow** at the bottom centre.

![Before adding the program, Build a Land Bird is highlighted on the right. The pointer is on the left arrow.](images/500-courseware-select.png)

### 11. Save the class

Check that **BUILD A LAND BIRD** now appears on the **left**, under **in the class**. It stays visible on the right too. Add it only once.

Click the **tick** at the bottom right. Wait until the class list returns. Repeat for any other classes that need the program.

![After adding the program, the left list shows Build a Land Bird below Bubble Sort. Click the tick to save.](images/500-courseware-save.png)

## Check the student menu

### 12. Start the program as a student

Return to Site Administration and log out using the bent arrow. Log in as a student enrolled in the class. On the project’s courseware image, use `student` and open **Icon-Look Class**.

Double-click the class, close any class message, then double-click the **BUILD A LAND BIRD** book. Scroll down if necessary. On our disk it was on the second page.

![The student’s class menu shows Build a Land Bird between Bubble Sort and Business Simulation.](images/500-courseware-student.png)

The screen may go black briefly. Press a key at the Ministry of Education screen and again at the title screen. We reached the owl and the **Continue** arrow with the diskette ejected after restarting the network.

## If something is missing

**No drives listed.** Wait for the watch pointer to disappear. Check that the host has mounted the diskette. Finish `verify_net` on the fileserver and reopen **Add a new application**. On this network, `files 2:/oess/` lists the OESS diskette’s contents.

**Installed but missing from the menu.** Check the left list in step 11, save with the tick and check the student’s [class enrolment](teaching-5.00.md#set-up-a-class). The program appears inside the class.

**Sector warnings.** A completed installation cannot prove every file is intact. Our Build a Land Bird capture reported CRC errors on side 1 at cylinder 66, sector 6 and cylinder 77, sector 8. We verified startup through the first interactive screen. Later activities remain untested.

**Older Ambience menus.** This walkthrough is for ICON-LOOK on release 5.00. The built-in installer created the launcher `/icon_look/if/blb_go` and the master application entry. It left the older Ambience list `/oess/OESS_LIST` unchanged.
