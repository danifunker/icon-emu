/*
 * mmcolour: Math Maze in the colours its pictures were drawn in.
 *
 *   mmcolour &          then start Math Maze
 *
 * The game gives every picture the same four colours and ignores the ones
 * stored in the picture's file. This runs beside it, looks at the screen
 * some seven times a second and loads the four colour registers to suit
 * what is there. The game itself is not changed. On screens with both people
 * and words it also turns the lettering from colour 1 (which the knight's
 * plume needs red) to colour 3, white, in the screen's memory.
 *
 * It ends by itself 15 seconds after the screen goes back to 80 columns, or
 * if no 40-column screen has come after 3 minutes.
 *
 * ICON, and ICON2 with the ICON emulator (icon_emul_start).
 * Build on the ICON as root:  cc mmcolour.c c=mmcolour
 */

#define LINE	80		/* bytes a line, 4 dots a byte, left dot lowest */
#define LINES	240
#define TICKS	3		/* between looks, 50 ms each */

#define TIMER_WAKEUP	0
#define RELATIVE	1

#define PORT_B		0xF983	/* bit 2 set: 80 columns, one bit a dot */
#define COLOURS		0xF900	/* four registers, 2 apart */

/* A piece of a screen: line, first byte, count, bytes. */
unsigned char castle[] = { 166, 8, 6, 0, 191, 170, 170, 170, 136,
			   166, 31, 4, 0, 85, 85, 85, 0 };
unsigned char cave[] =   { 166, 33, 6, 252, 204, 143, 136, 136, 136,
			   166, 45, 4, 255, 204, 255, 255, 0 };
unsigned char title[] =  { 90, 18, 10, 243, 255, 255, 252, 255, 171, 170, 250, 171, 15, 0 };
unsigned char choice[] = { 110, 16, 9, 192, 255, 255, 252, 255, 250, 171, 15, 171, 0 };

/* Colours for dots 0-3 (0 black, 2 dark green, 4 dark blue, 7 grey,
 * 9 red, C blue, F white). */
unsigned char c_text[] =   { 0xC, 0xF, 0x8, 0xF };
unsigned char c_dark[] =   { 0x0, 0xF, 0x2, 0xF };	/* text in the maze */
unsigned char c_people[] = { 0x0, 0x9, 0x2, 0xF };
unsigned char c_map[] =    { 0x0, 0x7, 0x2, 0xF };
unsigned char c_castle[] = { 0xC, 0x7, 0x2, 0x4 };
unsigned char c_cave[] =   { 0x8, 0x9, 0x1, 0x0 };

/* Point the extra segment at the screen: its segment is word 62h of the
 * system block, whose far address is at 0000:0180. */
find_screen()
{
	unsigned *p;
	unsigned seg;

	set_extra_segment(0);
	p = 0x182;
	seg = @p;
	p = 0x180;
	p = @p + 0x62;
	set_extra_segment(seg);
	seg = @p;
	set_extra_segment(seg);
}

/* Is every one of these pieces on the screen? */
shows(t)
unsigned char *t;
{
	unsigned char *p;
	int n;

	while (*t) {
		p = *t * LINE + t[1];
		n = t[2];
		t += 3;
		while (n--)
			if (@p++ != *t++)
				return 0;
	}
	return 1;
}

/* The maze's map: both sides of its frame, on four lines. */
map()
{
	unsigned char *p;
	int y;

	for (y = 20; y <= 200; y += 60) {
		p = y * LINE;
		if (@(p + 3) || (@(p + 4) & 3) != 3)
			return 0;
		if ((@(p + 61) & 0xF0) != 0xF0 || @(p + 62))
			return 0;
	}
	return 1;
}

/* A fight: the frame round the question, in colour 1 or (whitened) 3. */
fight()
{
	unsigned char *p;
	int y;

	for (y = 21; y <= 207; y += 62) {
		p = y * LINE;
		if (!(@(p + 45) & 0x40) || !(@(p + 79) & 0x40))
			return 0;
	}
	p = 19 * LINE + 60;
	if ((@p & 0x55) != 0x55)
		return 0;
	p += 189 * LINE;
	return (@p & 0x55) == 0x55;
}

/* In a fight, does this line hold only words from the left edge on? That is
 * so in the answer's box and a hint's, which end at byte 43 whatever their
 * height, in the result's, which ends at 34, and in the buttons below. */
boxed(y)
int y;
{
	unsigned char *p;
	int a, b, c;

	if (y > 208)
		return 1;
	p = y * LINE;
	a = @p;
	if ((a & 0xFD) != 1 && (a & 0x55) != 0x55)
		return 0;
	c = @(p + 34);
	b = @(p + 43);
	if ((a & 0xFD) == 1)
		return (b & 0x7F) == 0x40 || (c & 0xFD) == 1 && !@(p + 38);
	return (b & 0x55) == 0x55 || (c & 0xFD) == 1 && !@(p + 38);
}

/* Are there dots of colour 2, more than the pointer has? All pictures have
 * them and text does not. Every sixth line is enough. */
picture()
{
	unsigned *p, *end;
	unsigned w;
	int y, n;

	n = 0;
	for (y = 2; y < LINES; y += 6) {
		p = y * LINE;
		end = p + LINE / 2;
		do {
			if (w = @p++)
				for (w = (w >> 1) & ~w & 0x5555; w; w &= w - 1)
					if (++n > 12)
						return 1;
		} while (p < end);
	}
	return 0;
}

/* On one line, from byte "from" on, make every run of colour 1 that has colour 0 at both ends
 * colour 3: that is lettering, while a picture's colour 1 touches its other
 * colours. Only ever sets bits, a byte at a time, so it cannot undo what the
 * game draws meanwhile. */
whiten(y, from)
int y, from;
{
	unsigned char line[LINE + 1];
	unsigned char *p, *s;
	int x, a, d, last;

	p = y * LINE + from;
	a = 0;
	for (x = from; x < LINE; ++x)
		a |= line[x] = @p++;
	if (!a)
		return;
	line[LINE] = 0;
	p = y * LINE;
	last = 0;
	for (x = from * 4; x < LINE * 4;) {
		s = line + (x >> 2);
		if (!(x & 3) && !*s) {
			last = 0;
			x += 4;
			continue;
		}
		d = (*s >> ((x & 3) << 1)) & 3;
		if (d != 1) {
			last = d;
			++x;
			continue;
		}
		a = x;
		while (d == 1) {
			++x;
			d = (line[x >> 2] >> ((x & 3) << 1)) & 3;
		}
		if (!last && !d || y > 208)	/* only buttons down there */
			for (; a < x; ++a)
				@(p + (a >> 2)) |= 2 << ((a & 3) << 1);
		last = 1;
	}
}

load(c)
unsigned char *c;
{
	int i;

	for (i = 0; i < 4; ++i)
		io_out(COLOURS + 2 * i, c[i]);
}

main()
{
	int y, i, letters, maze;
	unsigned wide, seen;

	set_priority(4);	/* the game runs at 4 and never waits */
	y = wide = seen = maze = 0;
	for (;;) {
		set_timer(TIMER_WAKEUP, RELATIVE, TICKS);
		if (io_in(PORT_B) & 4) {
			if (++wide > (seen ? 100 : 1200))
				exit(0);
			continue;
		}
		wide = 0;
		seen = 1;
		find_screen();
		letters = 0;
		if (shows(castle)) {
			load(c_castle);
			maze = 0;
		} else if (shows(cave)) {
			load(c_cave);
			maze = 1;
		} else if (shows(title) || shows(choice)) {
			load(c_people);
			letters = 1;
			maze = 0;
		} else if (map()) {
			load(c_map);
			maze = 1;
		} else if (picture()) {
			load(c_people);
			if (fight())
				letters = 2;
		} else
			load(maze ? c_dark : c_text);
		if (letters)		/* a quarter of the screen each time */
			for (i = 0; i < 60; ++i) {
				/* outside the boxes, only the question */
				whiten(y, letters == 2 && !boxed(y) ? 45 : 0);
				if (++y >= LINES)
					y = 0;
			}
	}
}
