# Administering release 4.10.05

For the person who runs the network. Log in as `root` (password `superuser` until you change it). Your prompt is `$`.

Do this from a workstation. Leave the fileserver at its login prompt.

*The users and classes shown here are made up for this guide.*

## First-day checklist

After [installing the system](../REBUILD.md):

1. Switch on the fileserver, then every workstation.
2. Run **`verify_net`**. It records the machines and drives in the hardware database. Until you do this, `new_user` refuses every account with "Invalid cluster id".
3. Change root's password: `new_password`.
4. Set up the [printer](#printers).
5. Create the [classes](#accounts).
6. Make a [backup](#backups).

**Answer `verify_net` carefully.** It may ask whether to remove a machine it can't find. Answer `n` if the machine is only switched off. Type just `y` or `n`, without Enter: the Enter can answer the next question.

## Accounts

### Plan the numbers

Each user has a number, group.member.

| User | Number |
|---|---|
| Students | group = the class, member = assigned for you |
| A class's teacher | the same group, member **255** |
| Site administrator | 255.255 |

Give each class its own group from 1 up, and write down which is which. The system stores only the number, not a class name. Group 0 holds three of the [accounts that come with the system](README.md#what-a-new-system-contains).

### Add one user

Type `new_user` and answer the questions. The usual answers for a student:

| Question | Answer |
|---|---|
| Login name | Up to 16 letters and digits, no spaces |
| Password, twice | Up to 20 characters, or Enter for none |
| Privileged User? | `n` |
| Group number | The class's group |
| Cluster id | Enter |
| Home directory, entry program, `.login` different? | `n` to each |
| Should this user be added? | `y` |

**A teacher's account is simplest to make from a file,** as below, because you choose the 255 yourself.

### Add a whole class

Write a text file with `edit`, here called `class5`. Each login name starts at the left; the lines after it are indented with a tab.

```
teacher1
	pass1
	5.255
student1
	pass2
student2
	pass3
```

The indented lines are, in order: password, user number, home folder, entry program, cluster. You can stop after any of them. Here only the teacher needs a number. Then:

```
$ new_user g=5 f=class5
```

`g=5` puts everyone in group 5. Each account is confirmed with `User "student1" was created.`

**Give every student at least a password line.** In our test, a bare name on the last line got an account with no entry program, so its `.login` won't run.

Delete the file afterwards (`frel class5`). It holds everyone's password, and other users can read it.

### Start students in House

A user's `.login` file runs each time they log in. This one opens House and logs them out when they leave it:

```
$ echo house >1:/user/student1/.login
$ echo logoff >>1:/user/student1/.login
```

Write over the existing `.login` as shown, rather than deleting it and making a new one. That keeps it owned by the student and runnable.

This keeps students away from the prompt after House, but House's own QNX icon still opens one.

### Passwords

`new_password` asks for a login name, then the new password twice. You don't need the old one, except for another site administrator's account.

### Change or move a user

1. `convert_pass f=users` writes every account to a text file, without passwords.
2. Edit the file. Keep only the accounts you're changing.
3. `new_user f=users +o` writes them back. Passwords stay as they were.

To list all accounts on screen, type `convert_pass` alone.

### Remove users

Type `delete_user`, enter the name and answer `y`. For many at once, put the names in a file, one per line, and run `delete_user f=leavers`. That form doesn't ask you to confirm each one.

The account goes, but **a home folder with work in it stays** (`Cannot remove home directory`). Save anything worth keeping, then delete the rest:

```
$ cd 1:/user/student1
$ files                           look before you delete
$ frel *
$ cd 1:/user
$ drel student1
```

`frel *` removes files only. Empty and remove any subfolders the same way first.

## Printers

Set a printer up once:

```
$ attach_printer n=1 d=3 t=p1091
```

`n=1` is the fileserver, `d=3` its parallel port and `t=` the model. With no options the command asks for each.

| `t=` | Printer |
|---|---|
| `p1091` | Panasonic KX-P1091 (the one the emulator has) |
| `fx80` | Epson FX-80 |
| `ap1314`, `ap1327` | Unisys AP1314/1354, AP1327/1329 |
| `ap9206p` | Unisys AP9206, parallel |
| `s37p`, `s37s` | Unisys Model 37, parallel or serial |

| To | Type |
|---|---|
| See which printer each machine uses | `assign_printer +a` |
| Give workstation 20 a different printer ⚠ | `assign_printer n=20 P=P120-3` |
| Stop the current job, or all jobs ⚠ | `kill_print`, `kill_print +a` |
| Remove a printer ⚠ | `detach_printer P=P001-3` |

A printer's name is its node and port: `P001-3` is port 3 of node 1.

## Workstations and the network

The fileserver is always node 1. Workstations are numbered from 16.

| To | Do |
|---|---|
| See who is logged in | `who net` |
| Send everyone a message | `apb Please log off by 3:30`. They see it the next time they press Enter at the prompt |
| Add a new workstation ⚠ | Start it, log in on it as `root`, run `attach_net`, then switch it off and on |
| Remove one ⚠ | On that workstation: `detach_net` |
| Check the list against reality | Everything on, then `verify_net` |

## Software

Put the diskette in the fileserver's drive and type `install_software`. Choose the fileserver, then **Perform**. [The rebuild guide](../REBUILD.md#4-add-on-line-help) walks through this for Help and QDOS.

## Diskettes

```
$ fdformat 2                      format: 640K
$ dinit 2                         set up an empty file system
```

Both erase the diskette. For 800K, use `fdformat 2 t=80 n=10 h=2`. To wipe a diskette that's already formatted, `dinit 2` is enough.

## Backups

**In the emulator,** the best backup is a copy of the whole disk: switch everything off and click **Download .img**. On a real machine, or for a few folders, use diskettes.

Save one folder with everything in it:

```
$ backup 1:/user/student1 [1]2:/student1 +a +d +o
```

`+a` takes all files, not just today's. `+d` keeps their dates and `+o` their owners. **Without `+o`, the copies all belong to you.**

Restore by swapping the two places:

```
$ backup [1]2:/student1 1:/user/student1 +a +d +o
```

Save only what changed since a date: ⚠

```
$ backup 1:/user [1]2:/user d=01-12-94 +d +o
```

A suggested routine:

| When | What |
|---|---|
| Every week | `/user` |
| After adding accounts, machines or printers | `/config`: the `user_dbase` and `hw_dbase` files, `net.config` and the `print` folder |
| End of term | Everything, kept somewhere else |

Try restoring a file now and then. A backup you haven't tested may not be one.

## Looking after the disk

- **Free space:** `query 1` (and `query 3` on a 64 MB disk).
- **Check the file system:** `chkfsys 1`. It should end with "Rebuilt bitmap agrees with existing bitmap".

**Before `chkfsys`, switch everything off, then start only the fileserver and one workstation.** The system's help warns that other active workstations could lead to a damaged disk.

If it reports damaged files, copy what you can to a diskette, remove each damaged file with `zap` (not `frel`), and run `chkfsys` again. Let it rewrite the bitmap once no errors are left. ⚠

## Starting up and shutting down

**On:** fileserver first. When it shows `Login:`, switch on the workstations.

**Off:** there is no shutdown command.

1. Ask everyone to log off, and check with `who net`.
2. Switch off the workstations.
3. Wait until the fileserver's disk light has been off for a few seconds, then switch it off.

## Troubleshooting

| Problem | Try |
|---|---|
| "Invalid cluster id" from `new_user` | `verify_net` |
| "Node 1 not found in network" from `attach_printer` | `verify_net` |
| A user gets `%` and you expected `#` | Their member number isn't 255. Check with `convert_pass` |
| Workstations won't start | Is the fileserver at `Login:`? Then switch the workstation off and on |
| Files left "busy" after a power cut | `chkfsys 1` |
| The network hangs ⚠ | Restart the fileserver, then every workstation |
| Wrong date on the login screen | The system stores only 1980 to 1995. See [Dates](../ADMIN.md#dates) |
