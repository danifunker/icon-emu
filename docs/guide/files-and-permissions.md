# Files and permissions

This page applies to both releases. Students who stay in House or ICON-LOOK rarely need it. Teachers and administrators will.

*The users and classes shown here are made up for this guide.*

## Where a file is

A full path names the machine, the drive and the folder:

```
[1]1:/user/student1/story
 │ │  └ folder and file
 │ └ drive 1
 └ node 1, the fileserver
```

On a network with one fileserver you can leave out `[1]`: `1:/user/student1/story`. For a file in your current folder, the name alone is enough: `story`.

| Drive | What it is, seen from a workstation |
|---|---|
| `1:` | The fileserver's hard disk |
| `[1]2:` | The fileserver's diskette drive |
| `3:` | The second half of a 64 MB hard disk |
| `5:` | The workstation's own diskette drive, if it has one |

Everyone's home folder is `1:/user/` followed by their login name.

**Names** can have up to 16 letters, digits, `.`, `_` and `$`, but can't start with `$`. Capitals matter: `Story` and `story` are two files. Spaces aren't allowed.

## Commands for files

| To | Type |
|---|---|
| See where you are | `pwd` |
| List names (folders have a `+`) | `ls` |
| List sizes and dates, including subfolders | `files` |
| List owners and permissions too | `files +v` |
| Go into a folder, up one, or home | `cd work`, `cd ^`, `cd` |
| Show a file | `cat story`, or `p story` |
| Edit a file | `edit story` |
| Copy a file | `copy story work/story2` |
| Copy a folder and everything in it | `backup work work2 +a` |
| Rename | `chattr story n=essay` |
| Make a folder | `mkdir work` |
| Delete files | `frel story` |
| Delete an empty folder | `drel work` |
| Print | `print story` |
| See how full a drive is | `query 1` |
| Find files by name | `files p=*.bas` |

Three things to watch:

- **`copy` needs a file name at both ends.** `copy story [1]2:/story` works; a drive or folder on its own doesn't.
- **There is no undo.** `frel` deletes at once, and `frel *` deletes every file in the folder.
- **`backup` copies only files changed today** unless you add `+a`.

`help copy` shows the manual page for a command: `f` and `b` turn the page, `q` leaves. `copy ?` (with the space) shows a short reminder. On 4.10.05, `help` needs the [Help diskette](../REBUILD.md#4-add-on-line-help) installed.

## Who can do what

Every file belongs to a user number, written group.member: `5.1` is member 1 of group 5. `files +v` shows it along with three sets of letters, for the **owner**, for other members of the **same group**, and for **everyone else**:

```
 Blks  X Loc   Grp Mem Attr   G-Perm-O    Date      Time Name
    1  1 026B0 005 000 m-awr ----r ----r  6-Dec-94 12:29 story
                       owner group everyone
```

| Letter | On a file | On a folder |
|---|---|---|
| `r` | Read, copy, print | List what's in it |
| `w` | Overwrite or delete | |
| `a` | Add to the end | |
| `e` | Run as a program | |
| `c` | | Create files in it |
| `b` | | Block access to everything below |
| `m` | Change permissions, name and date | The same |

**New files can be read by everyone.** Only the owner can change them, but any student can open another's work. To prevent that, take the permission away.

Change permissions with `chattr`. `a=` is the owner, `pg=` the group, `po=` everyone else, and `p=` is both of the last two:

| To | Type |
|---|---|
| Make a file private | `chattr diary p=-r` |
| Let only my group read it | `chattr notes po=-r pg=+r` |
| Protect a file from my own mistakes | `chattr final a=-wa` |
| Undo that | `chattr final a=+wa` |
| Let my group put files in a folder | `chattr shared pg=+c` |
| Make a script or program runnable | `chattr menu a=+e p=+e` |

A private file is still open to the group's member 255 (the class's teacher on 4.10.05) and to the site administrator.

> **Never remove `m` from a file that has no `w`.** The system's own help warns that such a file can never be changed or deleted again, even by you.

## Diskettes

Put the diskette in the fileserver's drive and use `[1]2:`.

```
ls [1]2:/                         what's on it
copy story [1]2:/story            save to diskette
copy [1]2:/story story            bring back
query [1]2                        space left
```

A new diskette must be prepared first. On 4.10.05 the site administrator does this; on 5.00 teachers have a Diskette Toolbox for it. ⚠ The steps are in the administrator guides. **Preparing a diskette erases it.**
