/*
 * spectricon_patcher: patch a Spectron 2.11A CONTROL.EXE licence record.
 *
 * Usage:
 *   spectron_patcher [file] [serial] [--bypass]
 *
 * file    path to CONTROL.EXE (default /spectricon/progs/CONTROL.EXE)
 * serial  expected fileserver serial number, decimal or 0x hex
 *         (default 0)
 * --bypass  also patch the licence validator to return 0 and skip the
 *           optional user-count check.
 *
 * The record is at file offset 0x9FE7 and is 0x117 bytes long.  The
 * fingerprint is taken from the file's own QNX directory entry via
 * get_dir_entry().
 *
 * Build on the ICON (Quantum C Compiler 3.00):
 *   cc spectron_patcher.c c=spectron_patcher
 */

#include <stdio.h>

extern long atol();
extern unsigned nv_read();
extern int open();
extern int close();
extern int get_dir_entry();
extern FILE *fdopen();
extern FILE *fopen();
extern long ftell();
extern int read();
extern int write();
extern long lseek();
extern char *malloc();

#define REC_OFFSET 0x9fe7L

/* Read the fileserver's hardware serial number from NVRAM words 1 and 2
 * and turn it into the 9-digit serial number Spectron expects. */
long get_serial()
{
	unsigned w1, w2;

	w1 = nv_read(1);
	w2 = nv_read(2);
	return (((w1 & 0xf0) >> 4) + 80) * 10000000L
	     + (w1 & 0x0f) * 100000L
	     + ((w2 & 0x7c00) >> 10) * 1000L
	     + (w2 & 0x03ff);
}
#define REC_SIZE 0x117
#define CODE_FUNC_CHECK 0xaa22
#define CODE_JNZ_ERROR 0xa95a

char rec[REC_SIZE];
char *filebuf;

put16(p, v)
char *p;
unsigned v;
{
	p[0] = v & 0xff;
	p[1] = (v >> 8) & 0xff;
}

put32(p, v)
char *p;
long v;
{
	p[0] = v & 0xff;
	p[1] = (v >> 8) & 0xff;
	p[2] = (v >> 16) & 0xff;
	p[3] = (v >> 24) & 0xff;
}

unsigned get16(p)
char *p;
{
	return (p[0] & 0xff) | ((p[1] & 0xff) << 8);
}

long get32(p)
char *p;
{
	return (long)(p[0] & 0xff)
	     | ((long)(p[1] & 0xff) << 8)
	     | ((long)(p[2] & 0xff) << 16)
	     | ((long)(p[3] & 0xff) << 24);
}

unsigned checksum(p, n)
char *p;
int n;
{
	int i;
	int sum;

	sum = 0;
	for (i = 0; i < n; i++) {
		if (p[i] & 0x80)
			sum -= 256 - (p[i] & 0xff);
		else
			sum += p[i];
	}
	return sum & 0xffff;
}

int get_fp(path, fp1, fp2)
char *path;
long *fp1, *fp2;
{
	int fd;
	FILE *fp;
	char buf[48];
	int r;

	fd = open(path, 0x2be);
	if (fd < 0)
		return -1;
	fp = fdopen(fd, "r");
	if (fp == 0) {
		close(fd);
		return -1;
	}
	r = get_dir_entry(fp, buf);
	fclose(fp);
	if (r != 0)
		return r;
	*fp1 = get32(buf + 1);
	*fp2 = get32(buf + 5);
	return 0;
}

/* Map a code-segment offset to a file offset in a QNX 2 load file. */
long map_load_offset(data, len, seg, off)
char *data;
long len;
int seg;
unsigned off;
{
	int pos;
	int t;
	int s;
	unsigned o;
	unsigned l;

	pos = 14;
	while (pos + 6 <= len) {
		t = data[pos] & 0xff;
		if (t == 2) {
			s = data[pos + 1] & 0xff;
			o = get16(data + pos + 2);
			l = get16(data + pos + 4);
			if (s == seg && off >= o && off < o + l)
				return (long)pos + 6 + (off - o);
			pos += 6 + l;
		} else if (t == 3) {
			pos += 4;
		} else {
			break;
		}
	}
	return -1L;
}

main(argc, argv)
int argc;
char **argv;
{
	char *file;
	char *serial_str;
	int bypass;
	long fp1, fp2, serial;
	long size, pos;
	long total;
	int n;
	FILE *fp;
	int fd;
	int i;

	filebuf = malloc(70000);
	if (filebuf == 0) {
		printf("spectron_patcher: out of memory\n");
		return 1;
	}

	file = 0;
	serial_str = 0;
	bypass = 0;
	for (i = 1; i < argc; i++) {
		if (argv[i][0] == '-' && argv[i][1] == '-' && argv[i][2] == 'b')
			bypass = 1;
		else if (file == 0)
			file = argv[i];
		else if (serial_str == 0)
			serial_str = argv[i];
	}
	if (file == 0)
		file = "/spectricon/progs/CONTROL.EXE";

	fp = fopen(file, "r");
	if (fp == 0) {
		printf("spectron_patcher: cannot open %s\n", file);
		return 1;
	}
	fseek(fp, 0L, 2);
	size = ftell(fp);
	fseek(fp, 0L, 0);
	if (size <= 0 || size > 70000) {
		printf("spectron_patcher: bad file size %ld\n", size);
		fclose(fp);
		return 1;
	}
	total = 0;
	while (total < size) {
		n = fread(filebuf + total, 1, size - total, fp);
		if (n <= 0)
			break;
		total += n;
	}
	fclose(fp);
	if (total != size) {
		printf("spectron_patcher: cannot read %s\n", file);
		return 1;
	}

	/* Copy the existing record. */
	for (i = 0; i < REC_SIZE; i++)
		rec[i] = filebuf[REC_OFFSET + i];

	if (rec[0] != 0x95 || rec[1] != 0xa6 || rec[2] != 0x6a || rec[3] != 0x59) {
		printf("spectron_patcher: licence record magic not found\n");
		return 1;
	}

	/* Update fingerprint from the file's directory entry. */
	if (get_fp(file, &fp1, &fp2) != 0) {
		printf("spectron_patcher: cannot read fingerprint\n");
		return 1;
	}
	put32(rec + 0x105, fp1);
	put32(rec + 0x109, fp2);

	/* Update serial number. */
	if (serial_str != 0)
		serial = atol(serial_str);
	else
		serial = get_serial();
	put32(rec + 0x111, serial);

	/* Recompute checksum. */
	put16(rec + 0x115, checksum(rec, 0x115));

	/* Put the record back into the file image. */
	for (i = 0; i < REC_SIZE; i++)
		filebuf[REC_OFFSET + i] = rec[i];

	/* Optional bypass: patch the validator to return 0. */
	if (bypass) {
		pos = map_load_offset(filebuf, size, 0, CODE_FUNC_CHECK);
		if (pos >= 0) {
			filebuf[pos] = 0x31;
			filebuf[pos + 1] = 0xc0;
			filebuf[pos + 2] = 0xc3;
		}
		pos = map_load_offset(filebuf, size, 0, CODE_JNZ_ERROR);
		if (pos >= 0) {
			filebuf[pos] = 0xeb;
			filebuf[pos + 1] = 0x17;
		}
	}

	/* Write the whole file back. */
	fp = fopen(file, "w");
	if (fp == 0) {
		printf("spectron_patcher: cannot write %s\n", file);
		return 1;
	}
	total = 0;
	while (total < size) {
		n = fwrite(filebuf + total, 1, size - total, fp);
		if (n <= 0)
			break;
		total += n;
	}
	fclose(fp);
	if (total != size) {
		printf("spectron_patcher: cannot write %s\n", file);
		return 1;
	}

	printf("spectron_patcher: patched %s fp1=%lx fp2=%lx serial=%ld%s\n",
	       file, fp1, fp2, serial, bypass ? " (bypass)" : "");
	return 0;
}
