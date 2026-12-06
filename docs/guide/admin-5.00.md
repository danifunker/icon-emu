# Administering release 5.00

You run a 5.00 network from ICON-LOOK's **Site Administration** screen, with the QNX shell for a few jobs. Read [Using 5.00](using-5.00.md) first for the basics of ICON-LOOK.

Log in with an account whose type is **Administrator**. A new system doesn't have one yet: see [Create the first administrator](#create-the-first-administrator).

![Site Administration](images/500-site-admin.png)

| Item | For |
|---|---|
| Master List of Tools and Applications | Installing and removing software |
| Master List of Staff and Students | Accounts |
| Master List of Classes | Classes |
| Master List of Hardware | Fileservers, workstations and printers |
| QNX Command-line Shell | Typed commands. Control-D comes back |
| Application Support, Backup and Diagnostic toolboxes | Maintenance |

Two buttons at the bottom left matter too: the **scroll** changes the message everyone sees at login, and the **blocks** open the [site settings](#site-settings).

`root` gives you a plain `$` prompt instead of this desktop.

*The users and classes shown here are made up for this guide.*

## First-day checklist

1. Switch on every machine and log in as `root`, password `superuser`.
2. **Run `verify_net`.** This records the machines and their drives.
3. [Create the first administrator](#create-the-first-administrator), and log in as it.
4. Change the passwords of `root` and your own account.
5. Set the [site settings](#site-settings) and the login message.
6. Set up [printers](#hardware-and-printers).
7. Install [applications](#applications).
8. Add staff, then students, then classes.
9. Make a [backup](#backups).

**Don't skip `verify_net`.** Without it, adding a user can fail with "**The disk is full. The user was not added.**", even on an empty disk, because ICON-LOOK doesn't know about the drives yet.

When it asks a question, press just `y` or `n`, without Enter: the Enter can answer the next question. Answer `n` to anything about a machine that's only switched off.

### Create the first administrator

You need an ICON-LOOK administrator to add ICON-LOOK users, and a new system has none. `root` can make one with the tool that adds users from a list. This creates `siteadmin`, password `changeme`.

Log in as `root` and type:

```
cd /icon_look/tboxes/batch
copy data/user_list.wf 1:/tmp/user_list
chattr data/user_list.wf a=+wa
```

Then type this as **one line**. It wraps on the screen; don't press Enter until the end.

```
echo "siteadmin       changeme            Administrator       Site                Administrator    0  1[001]1:/user/siteadmin       255255E  YSmallYYY" >>data/user_list.wf
```

**The spaces matter**, because each item has a fixed width. Check the line before you press Enter, especially if you pasted it into the emulator: long lines can come out garbled. Then:

```
/icon_look/cmds/update_wf_user +a
copy 1:/tmp/user_list data/user_list.wf
frel 1:/tmp/user_list
logoff
```

No message means it worked. The copies put the empty list back, so the password isn't left in it. Log in as `siteadmin`, and Site Administration appears.

If you get an error naming a field, the spacing is off. Put the list back with the `copy` line and try again.

Disks built with this project's scripts already have an administrator; [the rebuild guide](../REBUILD.md#release-500-on-a-large-disk) gives its name.

## Accounts

Double-click **Maintain Master List of Staff and Students**. The first letter shows each person's type:

| Letter | Type | Gets |
|---|---|---|
| A | Administrator | Site Administration |
| T | Teacher | A desktop, and control of their classes |
| S | Student | A desktop with their classes |
| X | Other | The QNX prompt, no ICON-LOOK |

### Add a person

Click the **plus**. The example adds a student, `student1`.

![Adding a user](images/500-add-user.png)

1. Type the last name, first name, login and password. Enter moves to the next box. The login can have letters, digits, `.` and `_`.
2. Fill in the **grade**. Leave **group** and **member** as suggested unless you have a reason to change them.
3. Set the **user type**. It starts as Student.
4. Choose the other settings:
   - **User can change Password** starts as **N**. With N, only a teacher or administrator can change it.
   - **Character size**: Large gives 40 letters to a line.
   - **User can take screen snaps**: whether they may print the screen.
5. Click the **tick**, type the password again, and click its tick.

When it works, the screen changes to "Examine Detailed Information" and shows the new person. Click the plus to add another.

Create ICON-LOOK users here, not with the `new_user` command, which makes only type X accounts.

### Put a person in classes

![Enrolling a student](images/500-enrol.png)

1. Open the person and click the **triangle** (Change).
2. Click the **class** picture at the bottom.
3. Select a class on the right, then click the **left arrow**.
4. Click the **tick**, then the tick on the person's screen.

To enrol many students in one class, [edit the class](#classes) instead.

### Become another user

Select someone and click the **diamond**, or double-click them. You're now logged in as that person, without their password. It's the quickest way to see what a student sees. Use the door to leave; you then need to log in again as yourself. (For a type X user you get their prompt, and Control-D brings you back to the list.)

**A double click here doesn't open a person's details.** To look at those, select them and click the magnifying glass.

### Delete a person

Select them, click the **dustbin**, then the **tick**.

> **This deletes their files as well**, with no undo. Save the person first with the [Backup Toolbox](#backups), or have their teacher copy work to a class's display space, which stays.

### Many people at once ⚠

Click the **grid** in the list of people or classes to open the **Batch Toolbox**. It works from lists kept in Watfile, the database program:

1. **Create Watfile User List**, from a text file, the keyboard or the existing accounts.
2. Check the list in Watfile.
3. **Add Users to Database From Watfile User List**.

The same three steps exist for classes and enrolments. Add people and classes before enrolments. There are also tools to change or delete from a list; a delete list is worth checking twice.

## Classes

Double-click **Maintain Master List of Classes**. The plus adds a class, the triangle changes one, the branching arrows copy it and the dustbin deletes it.

The class editor is the same one teachers use: see [Set up a class](teaching-5.00.md#set-up-a-class). Two differences for you:

- Check the **teachers** list of a class you create. It starts with your own name.
- For a new class you can choose its **drive**, under the blocks. It can't be changed later.

Teachers can create their own classes, so you may need to do no more than add the accounts.

## Site settings

Click the **blocks** on the main screen.

![Site configuration](images/500-site-config.png)

| Setting | Meaning |
|---|---|
| Student Diskette Spaces Allowed | Whether students can use diskettes |
| Student Screen Snaps Allowed | Whether students can print the screen |
| Disable printing of Help | Y saves paper |
| Character size, Language | Defaults for the site |
| Pathname for Login Screen Display | The picture on the login screen |
| Partition Usage method | Which drive new users' files go on, when there's more than one |

## Applications

Double-click **Maintain Master List of Tools and Applications**.

**To see or switch off an application,** select it and click the magnifying glass. Click the triangle to change it; unticking **Active** takes it away without deleting it. ⚠

**To install one** ⚠: put its diskette in the drive, click the plus, choose the destination drive, the source drive and the application, then the tick. This is for Ontario (OESS) and school board courseware.

| Other software | Use, from the shell |
|---|---|
| System packages | `install_software` ⚠ |
| DOS programs | `install_dos_pgm` ⚠ |

After installing, add the application to the classes that need it. Nobody sees it until then.

## Hardware and printers

Double-click **Maintain Master List of Hardware**.

| To | Do |
|---|---|
| See a machine's details | Select it, click the magnifying glass |
| Mark a machine as away for repair ⚠ | Change it, tick **Being serviced** |
| Add a workstation ⚠ | Start the new machine first, then click the plus and choose the workstation picture |
| Add a printer ⚠ | Click the plus, choose the printer picture, fill in its node, port and type |
| Choose which machines use a printer ⚠ | Open the printer, click the workstation picture at the bottom |

You can also set up a printer from the shell, as on [4.10.05](admin-4.10.05.md#printers). 5.00 adds three types: `ap1337`, `ap9210` (Unisys) and `hp_ljet2` (HP LaserJet II). ⚠

## Backups

**In the emulator,** copy the whole disk: switch everything off and save the hard disk image. That covers everything below.

Otherwise use the **Backup Toolbox**: ⚠

| Tool | Saves or restores |
|---|---|
| Format and initialize a diskette for use in saving | Run this first on each new diskette. It erases it |
| Save / Restore a user | One person's files |
| Save / Restore class shared work | A class's display space |
| Save / Restore ICON-LOOK site configuration | Accounts, classes, enrolments, the application list and hardware |
| Display the label for an archive diskette | What's on a backup diskette |

- **Restoring a user needs the account to exist.** If you deleted it, add it again first.
- **The site configuration doesn't include anyone's files**, and restoring it puts back all the accounts as they were that day. Anyone added since disappears from the lists.

| When | What |
|---|---|
| After a round of changes to accounts or classes | Site configuration |
| Before deleting anyone | That user |
| Every week | Class shared work, and users with important files |

## Checks and repairs

The **Diagnostic Toolbox** has:

| Tool | When |
|---|---|
| Update the network configuration (`verify_net`) | After adding or moving machines. Everything on |
| Check the ICON-LOOK databases ⚠ | Lists look wrong |
| Check the password databases ⚠ | Only with more than one cluster fileserver |
| Check the filesystem (`chkfsys`) ⚠ | After a power cut. Only the fileserver and one workstation on |
| Check the hard disk for bad blocks ⚠ | Read errors |

## Starting up and shutting down

The same as 4.10.05: fileserver on first and off last. See [Starting up and shutting down](admin-4.10.05.md#starting-up-and-shutting-down).

`who net` in the shell doesn't list people who are in ICON-LOOK unless they're running an application, so look at the screens before you switch off.

## Troubleshooting

| Problem | Cause and fix |
|---|---|
| "The disk is full. The user was not added" | Run `verify_net`, then check the space with `query 1` |
| Error 13, "The database administrator has reported an error", when adding a user | See the note below |
| An application you added to a class isn't there | See the note below |
| A student sees no applications | Add some to the class, and check the student is in it |
| A new person gets a `%` prompt, not a desktop | They were made with `new_user`, or their type is Other |
| ICON-LOOK users can't log in at the fileserver | By design. Use a workstation, or a disk [set up for solo use](../REBUILD.md#release-500-on-a-large-disk) |
| "Student cannot be member 255" | Only teachers can have member number 255 |

**Note for 5.00 disks built with this project's scripts before 6 December 2026.** Their databases' "next number" counters were left behind the ready-made users and applications, so the first additions clash with existing records. A new user fails with Error 13 (on the courseware disk the third attempt worked), and an application added to a class isn't saved, with no message. Build the disk again with the current scripts to fix both. Release 5.00 itself doesn't have this fault.
