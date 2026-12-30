/*
 * spectricon_keygen: generate a Spectricon 2.11A licence record.
 *
 * Usage:
 *   spectricon_keygen [file] [serial] [outfile]
 *
 * file    path to the program whose directory entry is fingerprinted
 *         (default /spectricon/progs/CONTROL.EXE)
 * serial  expected fileserver serial number, decimal or 0x hex
 *         (default 0)
 * outfile if given, the 0x117-byte record is written there; otherwise it
 *         is printed as hex on stdout.
 *
 * The record is the one embedded in CONTROL.EXE at file offset 0x9FE7.
 * The fingerprint is bytes 1..8 of the file's 48-byte QNX directory entry
 * (first and last extent block numbers).
 *
 * Build on the ICON (Quantum C Compiler 3.00):
 *   cc spectricon_keygen.c c=spectricon_keygen
 */

#include <stdio.h>

extern long atol();
extern unsigned nv_read();
extern int open();
extern int close();
extern int get_dir_entry();
extern FILE *fdopen();
extern FILE *fopen();

#define REC_SIZE 0x117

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

char rec[REC_SIZE];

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

build(fp1, fp2, serial)
long fp1, fp2, serial;
{
	int i;

	for (i = 0; i < REC_SIZE; i++)
		rec[i] = 0;

	rec[0x00] = 0x95;
	rec[0x01] = 0xa6;
	rec[0x02] = 0x6a;
	rec[0x03] = 0x59;
	strcpy(rec + 0x04, "SPECTRICON 2.11A 10/14/93");
	put16(rec + 0x55, 0x0d40);
	put16(rec + 0x57, 0x0003);
	strcpy(rec + 0x59, "[1]1:/spectricon/");
	strcpy(rec + 0xaa, "progs/CONTROL.EXE");
	put16(rec + 0xfb, 0);
	put32(rec + 0xfd, 0L);
	put32(rec + 0x101, 0L);
	put32(rec + 0x105, fp1);
	put32(rec + 0x109, fp2);
	put16(rec + 0x10d, 0);
	put16(rec + 0x10f, 1);
	put32(rec + 0x111, serial);
	put16(rec + 0x115, checksum(rec, 0x115));
}

main(argc, argv)
int argc;
char **argv;
{
	char *file;
	char *serial_str;
	char *outfile;
	long fp1, fp2, serial;
	int r, i;
	FILE *out;

	file = "/spectricon/progs/CONTROL.EXE";
	serial_str = 0;
	outfile = 0;
	if (argc > 1)
		file = argv[1];
	if (argc > 2)
		serial_str = argv[2];
	if (argc > 3)
		outfile = argv[3];

	r = get_fp(file, &fp1, &fp2);
	if (r != 0) {
		printf("spectricon_keygen: cannot read fingerprint for %s (%d)\n", file, r);
		return 1;
	}
	if (serial_str != 0)
		serial = atol(serial_str);
	else
		serial = get_serial();

	printf("file=%s fp1=%lx fp2=%lx serial=%ld\n", file, fp1, fp2, serial);
	build(fp1, fp2, serial);

	if (outfile != 0) {
		out = fopen(outfile, "w");
		if (out == 0) {
			printf("spectricon_keygen: cannot write %s\n", outfile);
			return 1;
		}
		fwrite(rec, 1, REC_SIZE, out);
		fclose(out);
	} else {
		for (i = 0; i < REC_SIZE; i++)
			printf("%02x ", rec[i] & 0xff);
		printf("\n");
	}
	return 0;
}
