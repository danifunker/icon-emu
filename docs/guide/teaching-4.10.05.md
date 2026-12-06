# Teaching with release 4.10.05

In 4.10.05 a class is a **group number**. All the students in a class share it, and the teacher is **member 255** of the same group. The manuals call that person the *Classroom Administrator*.

Your prompt is `#` rather than the students' `%`. If you see `%`, your account isn't member 255, and the site administrator needs to change it.

*The users and classes shown here are made up for this guide.*

## What you can and can't do

| You can | Only the site administrator can |
|---|---|
| Open any file belonging to your group, even one a student made private | Add or delete students |
| Change, rename or delete those files | Reset a forgotten password |
| Put files into students' folders | Install software |
| Set up shared folders | Prepare diskettes, set up printers |

You have no special access to other classes' files.

## Looking at student work

```
# ls 1:/user/student1              what does this student have?
# cat 1:/user/student1/essay       read it
# print 1:/user/student1/essay     print it
# cd 1:/user/student1              work from their folder
# cd                               back to your own
```

Anything you can do to your own files, you can do to theirs. That includes deleting them, and there's no undo.

## A folder for handouts

Students can already read files in your home folder, so one folder is enough:

```
# mkdir handouts
# copy worksheet handouts/worksheet
# chattr handouts/worksheet a=-wa
```

The last line guards against overwriting it by accident. Students take their own copy:

```
% copy 1:/user/teacher1/handouts/worksheet worksheet
```

## A folder for handing in work

Let your group create files in one of your folders:

```
# mkdir handin
# chattr handin pg=+c
```

Students then copy work in:

```
% copy essay 1:/user/teacher1/handin/student2_essay
```

- Students can add files, but can't change or delete yours.
- Classmates can read what's handed in. If that matters, have students run `chattr 1:/user/teacher1/handin/student2_essay p=-r` afterwards. You can still read it.
- When the deadline passes, close the folder with `chattr handin pg=-c`.

## Giving work back

Copy the marked file into the student's folder:

```
# copy handin/student2_essay 1:/user/student2/essay_marked
```

The copy belongs to you, so the student can read it but not change it. They can make their own copy to keep working on it.

## Asking for accounts

Give the site administrator a list with each student's login name and first password, your class's group number, and your own name as the teacher. They can create the class in one step from a text file. [Add a whole class](admin-4.10.05.md#add-a-whole-class) shows the format; you can write it yourself in the Editor and hand it over.

Say whether students should start in House or at the prompt.
