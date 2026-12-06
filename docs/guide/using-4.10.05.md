# Using release 4.10.05

For students and anyone else with an account. If you run the class or the network, read this first, then the [teacher's](teaching-4.10.05.md) or [administrator's](admin-4.10.05.md) guide.

*The users and classes shown here are made up for this guide.*

## Log in and out

![The 4.10.05 login screen](images/410-login.png)

1. Sit at any workstation that shows `Login:`.
2. Type your login name and press Enter.
3. Type your password and press Enter. Nothing appears while you type it.

Capitals matter in both. If you see `Invalid password or login name`, start again from your name.

You then see either **House** or the **`%` prompt**, depending on how your account was set up.

**To log out,** type `logoff` at the prompt, or click the key in House. Don't just switch the workstation off with work still open.

**To change your password,** type `new_password`. It asks for your current password, then the new one twice. If you forget it, only the site administrator can set a new one.

## House: your files as rooms and notebooks

![House, showing a student's home folder](images/410-house.png)

If you're at the prompt, type `house` to open it. Folders are **doors** (rooms) and files are **notebooks**. The top line shows where you are.

| Icon at the top | What it does |
|---|---|
| Open door | Go back up one room |
| House | Go to your home room |
| Key | Leave House |
| QNX | Open a command prompt; Control-D comes back |
| Briefcase | Carry notebooks from one room to another ⚠ |

**House acts when you let go of ACTION, not when you press it.** A quick tap on a door or notebook seems to do nothing.

- **Open a notebook or a room:** point at it and *hold* ACTION. A small menu appears. Roll down to `edit` or `enter`, then let go.
- **Make a new notebook:** point just to the *right* of the blank notebook, where its name would be, and start typing. Press Enter when the name is done.
- **Make a new room:** do the same beside the blank door.

Along the bottom are scissors, a paste pot, a camera, glasses and a printer. To use them, first select an item by its **name** (not its picture), then click the icon: scissors cut, the camera copies, paste puts the item in the room you're in, glasses search, and the printer prints. ⚠

## The Editor

Open a notebook in House, or type `edit story`. Click where you want to type.

| Icon | What it does |
|---|---|
| Notebook (top left) | **Save** and keep working |
| Door | **Save and leave** |
| Pencil | A menu: open another notebook, add one to this one, change font, run a QNX command, or leave without saving |
| Scissors | Cut the highlighted text to the clipboard |
| Camera | Copy the highlighted text to the clipboard |
| Paste pot | Put the last cut or copied text at the marked place |
| Glasses | Find and replace |
| Pencil jar | Margins, centring, justifying and underlining |

**To highlight text,** hold ACTION at its start, roll to its end and let go.

**To leave without saving,** hold ACTION on the pencil, roll to *exit editor* and let go. If you've made changes, the Editor warns you the first time and lets you go the second.

**For help on an icon,** point at it and press HELP. For a menu item, keep ACTION held on it and press HELP.

Save often. If the workstation loses power, anything since the last save is gone.

## Working at the prompt

The `%` prompt takes typed commands. A first session might be:

```
% ls                        what files do I have?
% mkdir work                make a folder
% edit work/essay           write something
% print work/essay          print it
% logoff
```

[Files and permissions](files-and-permissions.md) has the full list, and explains how to keep a file private. **Other students can read your files unless you stop them:**

```
% chattr diary p=-r
```

## Printing

```
print essay                 print it
print c=2 essay             two copies
print s=3 e=5 essay         pages 3 to 5
print -h essay              without the date and page number at the top
```

The job goes into a queue on the network printer. `kill_print` stops the job that's printing, if it came from your workstation.

## Handing in work

Your teacher will tell you the folder to use. For example:

```
copy essay 1:/user/teacher1/handin/student2_essay
```

Put your name in the file name. To stop classmates from reading it, add:

```
chattr 1:/user/teacher1/handin/student2_essay p=-r
```

## If something goes wrong

| You see | It means |
|---|---|
| `permission denied` | The file or folder belongs to someone else |
| `unable to match file` | No file has that name. Check the spelling and capitals with `ls` |
| `Cmd not found` | No command has that name, or it's for administrators only |
| `** APB (12:41): … **` | A message from the administrator to everyone |
| Nothing responds | Press Control-C. If that fails, tell your teacher before switching off |
