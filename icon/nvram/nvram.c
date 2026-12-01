/*
 * nvram: show or change the ICON's NVRAM settings while the system runs.
 *
 *   nvram                      show the settings and the 16 words
 *   nvram NAME=VALUE ...       change settings (asks before writing)
 *   nvram NAME=VALUE ... +y    change them without asking
 *   nvram +h                   list the settings
 *
 * The names are those of icon-cli nvram. The kernel does the writing
 * (int 5Ch, see nvstub.a), so this runs the same on a real ICON and in
 * icon-emu. The ROM reads most settings at power-on, so they take effect
 * at the next restart.
 *
 * Build on the ICON (Quantum C Compiler 3.00):  cc nvram.c nvstub.a -c=nvram
 */

#include <stdio.h>

extern unsigned nv_read();

unsigned w[16];		/* the words as read */
unsigned nw[16];	/* the words as they will be */

char *loader_name[4] = { "floppy", "network", "hd", "rom" };
unsigned loader_bit[4] = { 0x2000, 0x1000, 0x4000, 0x8000 };

/* Word 0 options: a set bit means "not installed". */
char *opt_name[5] = { "local-floppy", "serial-ports", "rtc", "keyboard", "speech" };
unsigned opt_bit[5] = { 0x0008, 0x0010, 0x0020, 0x0080, 0x0100 };

usage()
{
	printf("use: nvram [NAME=VALUE]* [+y] [+h]\n");
	printf("With no settings, shows them. +y writes without asking.\n\n");
	printf("loaders       floppy,network,hd,rom in any mix, or none\n");
	printf("board         fileserver | workstation\n");
	printf("ram           128 | 256 | 384 | 512 | 1024 (KB)\n");
	printf("local-floppy, serial-ports, rtc, keyboard, speech: yes | no\n");
	printf("node, server  0-255 (decimal)\n");
	printf("boot-file     0-15 (1 = ws_boot, 2 = ws_fsys_boot)\n");
	printf("monitor       rgb | icon-colour | roland-colour | icon-mono | roland-mono\n");
	printf("palette       word 11, hex (four colour nibbles)\n");
	printf("crtc          R0-R9 as ten hex bytes: 38,28,2c,44,41,00,3c,3c,00,03\n");
	printf("hw-serial, sw-serial   e.g. 707-870712-867\n");
	printf("wN=HEX        raw word N (0-15); wN.B=0|1 sets bit B of word N\n");
	printf("The ROM reads most settings at power-on: restart afterwards.\n");
	exit(1);
}

/* String equality. */
same(a, b)
char *a, *b;
{
	while (*a && *a == *b) {
		++a;
		++b;
	}
	return *a == *b;
}

/* Parse a number in base 10 or 16; returns -1 if s is not one or exceeds max. */
long number(s, base, max)
char *s;
int base;
long max;
{
	long n;
	int d;

	if (base == 16 && s[0] == '0' && (s[1] == 'x' || s[1] == 'X'))
		s += 2;
	if (*s == 0)
		return -1L;
	n = 0L;
	for (; *s; ++s) {
		if (*s >= '0' && *s <= '9')
			d = *s - '0';
		else if (base == 16 && *s >= 'a' && *s <= 'f')
			d = *s - 'a' + 10;
		else if (base == 16 && *s >= 'A' && *s <= 'F')
			d = *s - 'A' + 10;
		else
			return -1L;
		n = n * base + d;
		if (n > max)
			return -1L;
	}
	return n;
}

/* yes/no: 1, 0, or -1 if neither. */
yes_no(s)
char *s;
{
	if (same(s, "yes") || same(s, "y") || same(s, "1") || same(s, "on"))
		return 1;
	if (same(s, "no") || same(s, "n") || same(s, "0") || same(s, "off"))
		return 0;
	return -1;
}

ram_kb(v)
unsigned v;
{
	switch (v & 0x0803) {
	case 0x0803:	return 128;
	case 0x0800:	return 256;
	case 0x0801:	return 384;
	case 0x0802:	return 512;
	case 0x0001:	return 1024;
	}
	return 0;
}

char *monitor(v)
unsigned *v;
{
	switch ((v[13] >> 2) & 3) {
	case 1:
		return "rgb";
	case 2:
		return (v[8] >> 8) == 0x3D ? "icon-colour" : "roland-colour";
	case 3:
		return (v[13] & 0xF) == 0xE ? "icon-mono" : "roland-mono";
	}
	return "unknown";
}

/* A serial number as nv_config prints it. */
serial(hi, lo)
unsigned hi, lo;
{
	printf("%d%02d-%02d%02d%02d-%03d", (hi >> 8) & 15, hi >> 12,
	       ((hi >> 4) & 15) + 80, hi & 15, (lo >> 10) & 31, lo & 0x3FF);
}

show(v)
unsigned *v;
{
	int i, k, any;

	printf("loaders       ");
	any = 0;
	for (i = 0; i < 4; ++i)
		if ((v[0] & loader_bit[i]) == 0) {
			printf(any ? ",%s" : "%s", loader_name[i]);
			any = 1;
		}
	printf(any ? "\n" : "none\n");
	printf("board         %s\n", (v[0] & 4) ? "workstation" : "fileserver");
	k = ram_kb(v[0]);
	if (k)
		printf("ram           %d\n", k);
	else
		printf("ram           unknown (w0 & 0803 = %04x)\n", v[0] & 0x0803);
	for (i = 0; i < 5; ++i)
		printf("%-13s %s\n", opt_name[i], (v[0] & opt_bit[i]) ? "no" : "yes");
	printf("node          %d\n", v[10] >> 8);
	printf("server        %d\n", v[10] & 0xFF);
	printf("boot-file     %d\n", v[12] & 0xF);
	printf("monitor       %s\n", monitor(v));
	printf("palette       %04x\n", v[11]);
	printf("crtc         ");
	for (i = 0; i < 10; ++i)
		printf(i ? ",%02x" : " %02x", (v[5 + i / 2] >> (8 * (i % 2))) & 0xFF);
	printf("\n");
	printf("hw-serial     ");
	serial(v[1], v[2]);
	printf("\nsw-serial     ");
	serial(v[3], v[4]);
	printf("\nwords 0-7    ");
	for (i = 0; i < 16; ++i)
		printf(i == 8 ? "\nwords 8-15    %04x" : " %04x", v[i]);
	printf("\n");
}

/*
 * A serial number such as 707-870712-867 into nw[at], nw[at+1]: the first
 * part is b then a (two digits), then yymmdd, then a sequence number.
 */
set_serial(s, at)
char *s;
int at;
{
	int len[3], k;
	long part[3];
	unsigned a, b, yy, mm, dd;

	for (k = 0; k < 3; ++k) {
		part[k] = 0L;
		len[k] = 0;
		while (*s >= '0' && *s <= '9' && len[k] < 7) {
			part[k] = part[k] * 10 + (*s++ - '0');
			++len[k];
		}
		if (len[k] == 0 || (k < 2 ? *s++ != '-' : *s != 0))
			return -1;
	}
	if (len[0] < 3 || len[1] != 6 || part[2] > 1023L)
		return -1;
	a = (unsigned)(part[0] % 100);
	b = (unsigned)(part[0] / 100);
	yy = (unsigned)(part[1] / 10000);
	mm = (unsigned)(part[1] / 100 % 100);
	dd = (unsigned)(part[1] % 100);
	if (a > 15 || b > 15 || yy < 80 || yy > 95 || mm > 15 || dd > 31)
		return -1;
	nw[at] = (a << 12) | (b << 8) | ((yy - 80) << 4) | mm;
	nw[at + 1] = (nw[at + 1] & 0x8000) | (dd << 10) | (unsigned)part[2];
	return 0;
}

/* Apply one NAME=VALUE to nw[]; returns 0, or prints why not and returns -1. */
set(arg)
char *arg;
{
	char name[40], *val, *p;
	int i, b;
	long n;

	for (i = 0; arg[i] && arg[i] != '=' && i < 39; ++i)
		name[i] = arg[i];
	name[i] = 0;
	if (arg[i] != '=') {
		printf("nvram: expected NAME=VALUE, not \"%s\"\n", arg);
		return -1;
	}
	val = arg + i + 1;

	for (i = 0; i < 5; ++i)
		if (same(name, opt_name[i])) {
			if ((b = yes_no(val)) < 0)
				goto bad;
			if (b)
				nw[0] &= ~opt_bit[i];
			else
				nw[0] |= opt_bit[i];
			return 0;
		}

	if (same(name, "loaders")) {
		nw[0] |= 0xF000;
		if (same(val, "none"))
			return 0;
		for (p = val; *p; ) {
			char item[12];

			for (i = 0; *p && *p != ',' && i < 11; ++i)
				item[i] = *p++;
			item[i] = 0;
			if (*p == ',')
				++p;
			for (b = 0; b < 4; ++b)
				if (same(item, loader_name[b]))
					break;
			if (b == 4) {
				printf("nvram: unknown loader \"%s\" (floppy, network, hd, rom)\n", item);
				return -1;
			}
			nw[0] &= ~loader_bit[b];
		}
		return 0;
	}
	if (same(name, "board")) {
		if (same(val, "fileserver"))
			nw[0] &= ~4;
		else if (same(val, "workstation"))
			nw[0] |= 4;
		else
			goto bad;
		return 0;
	}
	if (same(name, "ram")) {
		nw[0] &= ~0x0803;
		switch ((int)number(val, 10, 1024L)) {
		case 128:	nw[0] |= 0x0803; break;
		case 256:	nw[0] |= 0x0800; break;
		case 384:	nw[0] |= 0x0801; break;
		case 512:	nw[0] |= 0x0802; break;
		case 1024:	nw[0] |= 0x0401; break;	/* bit 10: Rel 2.11 ROM needs it */
		default:	goto bad;
		}
		return 0;
	}
	if (same(name, "node") || same(name, "server")) {
		if ((n = number(val, 10, 255L)) < 0)
			goto bad;
		if (name[0] == 'n')
			nw[10] = (nw[10] & 0x00FF) | ((unsigned)n << 8);
		else
			nw[10] = (nw[10] & 0xFF00) | (unsigned)n;
		return 0;
	}
	if (same(name, "boot-file")) {
		if ((n = number(val, 10, 15L)) < 0)
			goto bad;
		nw[12] = (nw[12] & 0xFFF0) | (unsigned)n;
		return 0;
	}
	if (same(name, "monitor")) {
		if (same(val, "rgb"))
			nw[13] = (nw[13] & ~0x000C) | 0x0004;
		else if (same(val, "icon-colour") || same(val, "icon-color")) {
			nw[13] = (nw[13] & ~0x000C) | 0x0008;
			nw[8] = (nw[8] & 0x00FF) | 0x3D00;
		} else if (same(val, "roland-colour") || same(val, "roland-color")) {
			nw[13] = (nw[13] & ~0x000C) | 0x0008;
			if ((nw[8] >> 8) == 0x3D)
				nw[8] = (nw[8] & 0x00FF) | 0x3C00;
		} else if (same(val, "icon-mono"))
			nw[13] = (nw[13] & 0xFFF0) | 0xE;
		else if (same(val, "roland-mono"))
			nw[13] = (nw[13] & 0xFFF0) | 0xF;
		else
			goto bad;
		return 0;
	}
	if (same(name, "palette")) {
		if ((n = number(val, 16, 65535L)) < 0)
			goto bad;
		nw[11] = (unsigned)n;
		return 0;
	}
	if (same(name, "crtc")) {
		unsigned r[10];
		char item[4];

		p = val;
		for (b = 0; b < 10; ++b) {
			for (i = 0; *p && *p != ',' && i < 3; ++i)
				item[i] = *p++;
			item[i] = 0;
			if ((n = number(item, 16, 255L)) < 0)
				goto bad;
			r[b] = (unsigned)n;
			if (b < 9 && *p++ != ',')
				goto bad;
		}
		if (*p)
			goto bad;
		for (b = 0; b < 5; ++b)
			nw[5 + b] = r[2 * b] | (r[2 * b + 1] << 8);
		return 0;
	}
	if (same(name, "hw-serial") || same(name, "sw-serial")) {
		if (set_serial(val, name[0] == 'h' ? 1 : 3) < 0)
			goto bad;
		return 0;
	}
	if (name[0] == 'w') {
		i = 0;
		b = -1;
		for (p = name + 1; *p >= '0' && *p <= '9'; ++p)
			i = i * 10 + *p - '0';
		if (p == name + 1 || i > 15)
			goto unknown;
		if (*p == '.') {
			b = 0;
			for (++p; *p >= '0' && *p <= '9'; ++p)
				b = b * 10 + *p - '0';
			if (b > 15)
				goto unknown;
		}
		if (*p)
			goto unknown;
		if (b < 0) {
			if ((n = number(val, 16, 65535L)) < 0)
				goto bad;
			nw[i] = (unsigned)n;
		} else {
			if ((n = yes_no(val)) < 0)
				goto bad;
			if (n)
				nw[i] |= 1 << b;
			else
				nw[i] &= ~(1 << b);
		}
		return 0;
	}
unknown:
	printf("nvram: unknown setting \"%s\" (nvram +h lists them)\n", name);
	return -1;
bad:
	printf("nvram: bad value for %s: \"%s\" (nvram +h lists them)\n", name, val);
	return -1;
}

/* Let the EEPROM finish programming: the kernel doesn't wait for it. */
settle()
{
	unsigned i, j;

	for (i = 0; i < 40; ++i)
		for (j = 0; j < 1000; ++j)
			;
}

main(argc, argv)
int argc;
char *argv[];
{
	int i, n, ask, changed, failed, c, k;

	for (i = 0; i < 16; ++i)
		nw[i] = w[i] = nv_read(i);

	ask = 1;
	n = 0;
	for (i = 1; i < argc; ++i) {
		if (same(argv[i], "+y")) {
			ask = 0;
			continue;
		}
		if (same(argv[i], "+h") || same(argv[i], "-h") || same(argv[i], "help"))
			usage();
		if (set(argv[i]) < 0)
			exit(1);
		++n;
	}
	if (n == 0) {
		show(w);
		exit(0);
	}

	changed = 0;
	for (i = 0; i < 16; ++i)
		if (nw[i] != w[i]) {
			if (!changed)
				printf("Changes:\n");
			printf("  w%-2d  %04x -> %04x\n", i, w[i], nw[i]);
			++changed;
		}
	if (!changed) {
		printf("Nothing to change: NVRAM already holds that.\n");
		exit(0);
	}
	if (ask) {
		printf("Write %s to NVRAM? (y/n) ", changed == 1 ? "this" : "these");
		c = getchar();
		for (k = c; k != '\n' && k != EOF; k = getchar())
			;
		if (c != 'y' && c != 'Y') {
			printf("Nothing written.\n");
			exit(1);
		}
	}

	failed = 0;
	for (i = 0; i < 16; ++i)
		if (nw[i] != w[i]) {
			nv_key(0xADB0);
			if (nv_write(i, nw[i]) != 0)
				++failed;
			settle();
		}
	for (i = 0; i < 16; ++i)
		if (nv_read(i) != nw[i]) {
			printf("nvram: w%d reads %04x after writing %04x\n", i, nv_read(i), nw[i]);
			++failed;
		}
	if (failed) {
		printf("nvram: the write did not take. Run nvram again to see what NVRAM holds.\n");
		exit(2);
	}
	printf("Written. The ICON uses the new settings from its next restart.\n");
	exit(0);
}
