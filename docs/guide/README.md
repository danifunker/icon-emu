# ICON system guides

How to use and run the two ICON system software releases, written for people rather than programmers. Pick your release, then your role.

| | Release 4.10.05 (October 1991) | Release 5.00 (December 1993) |
|---|---|---|
| **Everyone**: logging in, your files, printing | [Using 4.10.05](using-4.10.05.md) | [Using 5.00](using-5.00.md) |
| **Teachers**: classes and student work | [Teaching with 4.10.05](teaching-4.10.05.md) | [Teaching with 5.00](teaching-5.00.md) |
| **Site administrators**: accounts, network, backups | [Administering 4.10.05](admin-4.10.05.md) | [Administering 5.00](admin-5.00.md) |

[Install courseware and add it to a class](courseware-5.00.md) walks through a release 5.00 installation from a diskette image.

[Files and permissions](files-and-permissions.md) explains paths, drives and who can read what. It applies to both releases.

**Which release do I have?** The login screen says. 4.10.05 shows the slanted UNISYS ICON logo and "SSW Release 4.10.05". 5.00 shows the ICONIX logo, "System Release: 5.00" and boxes for Login and Password.

## The short version

An ICON network is one **fileserver**, which holds everyone's files, and a number of **workstations**, which start up from it. You can sit at any workstation and find your own files.

The main difference between the releases is how people get around:

- **4.10.05** gives you a command prompt, or **House**, a simple picture of your files. It has no idea of a "class" beyond a group number.
- **5.00** gives you **ICON-LOOK**, a point-and-click desktop. Classes are real things in it, with students, teachers, applications, a message and a shared space.

| Task | 4.10.05 | 5.00 |
|---|---|---|
| Add a student | `new_user` | Site Administration, Staff and Students |
| Add a whole class | `new_user` with a text file | Batch Toolbox (a Watfile list) |
| Create a class | Give the users the same group number | Site Administration or the teacher's own desktop |
| Reset a student's password | Site administrator only | The class's teacher, or the site administrator |
| Choose which programs a class sees | Not built in | The class editor |
| Share work with a class | A shared folder and permissions | Copy it to the class's display space |
| Back up | `backup` | Backup Toolbox, or `backup` |

## The three roles

| Role | User number | Prompt in the shell | Can do |
|---|---|---|---|
| Student (regular user) | group 0–254, member 0–254 | `%` | Manage their own files |
| Teacher | 4.10.05: member **255** of the class's group. 5.00: user type **Teacher** | `#` for member 255, otherwise `%` | Manage their class |
| Site administrator | **255.255** | `$` | Everything |

## What a new system contains

Both releases are installed with the same four accounts:

| Login | User number | What it's for |
|---|---|---|
| `root` | 255.255 | The site administrator. Password **`superuser`**; change it on a network that other people use |
| `supervisor` | 0.0 | Comes with the system; its home is the commands folder `/util` |
| `teacher` | 0.1 | An example account. Despite its name it has no special rights |
| `icon` | 0.2 | An example account with no password: press Enter when asked |

There are no students, classes or courseware. On 5.00 none of the four uses ICON-LOOK, so the first job is to [create its administrator](admin-5.00.md#create-the-first-administrator).

## Keys and pointer

- **ACTION** is the key beside the trackball that works like a mouse button. In the emulator, click the screen to capture the mouse; the left button is ACTION. See [Using the web page](../UI.md).
- **HELP** explains whatever is under the pointer.
- **Control-C** stops a command. **Control-D** closes a shell and takes you back to the program that opened it.

## About these guides

**The example users are made up.** We created `teacher1`, `student1`, `student2`, `siteadmin` and "Class 1" for these guides. They aren't real people, and they don't come with the system.

The procedures were tried on 4.10.05 (a fileserver and two workstations) and on 5.00 (a standalone ICON2) in the emulator. Steps marked ⚠ come from the system's on-line help, its own files or the original manuals, and haven't been tried.

To install a system in the first place, see [Rebuilding a network](../REBUILD.md). For the emulator's own features, MS-DOS, speech and other extras, see the [administrator notes](../ADMIN.md).
