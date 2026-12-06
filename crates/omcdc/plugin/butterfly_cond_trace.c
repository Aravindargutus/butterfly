/* SPDX-License-Identifier: MIT OR Apache-2.0 */
/* Copyright (c) 2026 Dhakshnamoorthy Durgaraj */
/*
 * butterfly-cond-trace: the QEMU TCG plugin of docs/design/object-mcdc.md §6.1
 * (feasibility prototype, §11). Plugin API >= 6 (QEMU 11).
 *
 * Arguments:
 *   plan=FILE          one line per observation point (condition, outcome
 *                      and return points): `HEX` records x0 in slot 0,
 *                      `HEX xN` records xN there (a cbz/tbz point's register)
 *   guard=HEX:LEN     required exactly once for a plan with a harness, absent otherwise
 *   boundary=HEX       address of monarch_test_boundary (TOR-MON-new-1)
 *   text=HEX:LEN       executable region hashed from guest memory at the
 *                      first executed instruction (BF-OMCDC-030/034)
 *   out=FILE           the trace to write (butterfly-cond-trace/1)
 *   run=ID             the run identifier (BF-OMCDC-045)
 *
 * The configuration (BF-OMCDC-041, 060) is measured here, not taken from
 * the caller: the SHA-256 of the code of the running QEMU and of this
 * plugin as they are loaded in memory, QEMU's plugin API version, and the
 * machine and CPU model of QEMU's own command line, each given exactly
 * once, and the options that change what the guest sees. Only the options
 * in ALLOWED may be given. A run in which any cannot be established does
 * not start.
 *
 * At each planned address, a per-instruction callback reads, *before* the
 * instruction executes: cpsr (NZCV, EL, SPSel), sp and x0. At the boundary
 * function's entry it reads x0 (kind) and x1 (ordinal). Records are written
 * at exit, with the JSON header and the sealing end record, byte for byte as
 * crates/omcdc/src/trace.rs reads them.
 *
 * Integrity (prototype review 2). Any failure writes NO trace, so the ingest
 * refuses the run instead of reading zeros:
 *   - every register read must succeed with a full value;
 *   - exactly one vCPU: a second vCPU fails the run, and each record carries
 *     its real vCPU index;
 *   - the executable region stays the flight code for the whole run: every
 *     CPU store is checked against it (a store into it fails the run), and
 *     it is re-hashed at every Monarch boundary and compared with the first
 *     hash (BF-OMCDC-034). Device (DMA) writers are excluded by the qualified
 *     configuration: a `virt` machine with no DMA-capable device attached.
 *
 * Prototype limits:
 *   - IRQ depth is not tracked (recorded as 0);
 *   - stores made inside QEMU helpers (for example DC ZVA) may not reach the
 *     store callback. The hash at every boundary still catches a lasting
 *     change, but not one undone before the next boundary (H80).
 *
 * QEMU exits with the guest's status even when this plugin refuses, so the
 * runner must treat a missing trace file as a failed run.
 */
#define _GNU_SOURCE /* dladdr */
#include <dlfcn.h>
#include <errno.h>
#include <glib.h>
#ifdef __APPLE__
#include <crt_externs.h>
#include <mach-o/dyld.h>
#else
#include <unistd.h>
#endif
#include <qemu-plugin.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;

#define RECORD 64
#define MAXPTS 65536

static uint64_t pts[MAXPTS];
static uint8_t pt_reg[MAXPTS]; /* the general register captured into slot 0 */
static int npts;
static uint64_t boundary;
struct code_range {
    uint64_t addr, len;
};
/* Only the hashed plan file supplies execution permissions. The command
 * line must describe the same ranges. A zero length means no range. */
static struct code_range flight, harness;
static char *out_path, *run_id, *plan_digest;
/* The measured configuration. */
static char *qemu_sha256, *plugin_sha256, *machine, *cpu_model, *options;
static int qemu_api;
static char image_digest[65];
static int hashed;
static unsigned int vcpu_count;
static uint64_t stores_checked;
/* BF-OMCDC-044: the most bytes a trace may hold (`max_mb=N`, else
 * BUTTERFLY_MAX_TRACE_MB, else 256 MiB). A run that would write more
 * writes no trace at all: volume is refused, never sampled. */
static uint64_t max_bytes;
static int failed; /* any failure: write no trace at all, so the ingest refuses the run */
static GByteArray *records;
static uint64_t nrecords;
static struct qemu_plugin_register *h_cpsr, *h_sp, *h_x[31];
/* Loadable segments (`seg=HEX:LEN`, repeatable): hashed in guest memory at
 * the first translation, before any guest instruction runs, so the run
 * shows which ELF was loaded (BF-OMCDC-030). */
#define MAXSEGS 16
static uint64_t seg_addr[MAXSEGS], seg_len[MAXSEGS];
static char seg_digest[MAXSEGS][65];
static int nsegs, segs_hashed;

/* Read a register that must come back exactly `width` bytes wide: 8 for
 * x0..x30 and sp, 4 for cpsr (review of d75bb85: a 4-byte read of a 64-bit
 * register must not pass). */
static uint64_t rd(struct qemu_plugin_register *h, guint width)
{
    GByteArray *b = g_byte_array_new();
    /* Plugin API 6: true on success, the value in `b` (target byte order).
     * A failed or short read must never become a recorded zero. */
    bool ok = qemu_plugin_read_register(h, b);
    uint64_t v = 0;
    if (!ok || b->len != width) {
        fprintf(stderr, "butterfly-cond-trace: a register read failed (ok %d, %u bytes)\n", ok, b->len);
        failed = 1;
    } else {
        memcpy(&v, b->data, b->len < 8 ? b->len : 8);
    }
    g_byte_array_free(b, TRUE);
    return v;
}

static void put64(uint8_t *p, uint64_t v)
{
    for (int i = 0; i < 8; i++) {
        p[i] = (uint8_t)(v >> (8 * i));
    }
}

static void emit(unsigned int vcpu, uint8_t kind, uint64_t addr, uint64_t cpsr, uint64_t sp, const uint64_t *regs, uint8_t nregs)
{
    if (failed) {
        return;
    }
    /* This record and the end record must still fit (the header is counted
     * when the trace is written). */
    if ((uint64_t)records->len + 2 * RECORD > max_bytes) {
        fprintf(stderr, "butterfly-cond-trace: the trace passes %llu bytes (BUTTERFLY_MAX_TRACE_MB)\n", (unsigned long long)max_bytes);
        failed = 1;
        return;
    }
    uint8_t r[RECORD] = {0};
    r[0] = kind; /* 0 point, 1 boundary */
    r[1] = 0;    /* irq depth: not tracked in the prototype */
    r[2] = (uint8_t)(vcpu > 255 ? 255 : vcpu);
    r[3] = nregs;
    put64(r + 8, addr);
    put64(r + 16, cpsr);
    put64(r + 24, sp);
    for (int i = 0; i < nregs; i++) {
        put64(r + 32 + 8 * i, regs[i]);
    }
    g_byte_array_append(records, r, RECORD);
    nrecords++;
}

static void hash_into(char *out65);

static void hash_region(void)
{
    hash_into(image_digest);
}

static void hash_into(char *out65)
{
    GByteArray *d = g_byte_array_new();
    enum qemu_plugin_hwaddr_operation_result res = qemu_plugin_read_memory_hwaddr(flight.addr, d, flight.len);
    if (res != QEMU_PLUGIN_HWADDR_OPERATION_OK || d->len != flight.len) {
        fprintf(stderr, "butterfly-cond-trace: cannot read the executable region %#llx+%llu\n",
                (unsigned long long)flight.addr, (unsigned long long)flight.len);
        failed = 1;
        g_byte_array_free(d, TRUE);
        return;
    }
    gchar *h = g_compute_checksum_for_data(G_CHECKSUM_SHA256, d->data, d->len);
    g_strlcpy(out65, h, 65);
    g_free(h);
    g_byte_array_free(d, TRUE);
}

static void on_point(unsigned int vcpu, void *ud)
{
    if (!hashed) {
        hash_region();
        hashed = 1;
    }
    uint64_t pc = (uint64_t)(uintptr_t)ud;
    if (pc == boundary) {
        /* The measurement window: the flight code must be unchanged at every
         * boundary (BF-OMCDC-034). */
        char now[65] = {0};
        hash_into(now);
        /* A region that cannot be read has already failed the run; `now`
         * then holds no digest to compare (review of cb634ae). */
        if (!failed && strcmp(now, image_digest) != 0) {
            fprintf(stderr, "butterfly-cond-trace: the executable region changed during the run\n");
            failed = 1;
        }
        uint64_t regs[2] = {rd(h_x[0], 8), rd(h_x[1], 8)};
        emit(vcpu, 1, pc, 0, 0, regs, 2);
    } else {
        uint8_t reg = 0;
        for (int k = 0; k < npts; k++) {
            if (pts[k] == pc) {
                reg = pt_reg[k];
                break;
            }
        }
        uint64_t regs[1] = {rd(h_x[reg], 8)};
        emit(vcpu, 0, pc, rd(h_cpsr, 4), rd(h_sp, 8), regs, 1);
    }
}

static int planned(uint64_t va)
{
    if (va == boundary) {
        return 1;
    }
    for (int k = 0; k < npts; k++) {
        if (pts[k] == va) {
            return 1;
        }
    }
    return 0;
}

/* Half-open ranges. Subtraction avoids wraparound at the end of memory. */
static int contains_insn(struct code_range r, uint64_t addr, uint64_t size)
{
    return size && size <= r.len && addr >= r.addr && addr - r.addr <= r.len - size;
}

static int overlaps_store(struct code_range r, uint64_t addr, uint64_t size)
{
    return r.len && (addr < r.addr ? r.addr - addr < size : addr - r.addr < r.len);
}

/* Every CPU store: one into the executable region fails the run. With the
 * MMU off (v1's qualified configuration), virtual is physical. */
static void on_store(unsigned int vcpu, qemu_plugin_meminfo_t info, uint64_t vaddr, void *ud)
{
    (void)vcpu;
    (void)ud;
    uint64_t size = 1ull << qemu_plugin_mem_size_shift(info);
    stores_checked++;
    if (overlaps_store(flight, vaddr, size) || overlaps_store(harness, vaddr, size)) {
        fprintf(stderr, "butterfly-cond-trace: a store into verified code at %#llx\n", (unsigned long long)vaddr);
        failed = 1;
    }
}

static void hash_segments(void)
{
    for (int i = 0; i < nsegs; i++) {
        GByteArray *d = g_byte_array_new();
        enum qemu_plugin_hwaddr_operation_result res = qemu_plugin_read_memory_hwaddr(seg_addr[i], d, seg_len[i]);
        if (res != QEMU_PLUGIN_HWADDR_OPERATION_OK || d->len != seg_len[i]) {
            fprintf(stderr, "butterfly-cond-trace: cannot read the loaded segment %#llx+%llu\n",
                    (unsigned long long)seg_addr[i], (unsigned long long)seg_len[i]);
            failed = 1;
        } else {
            gchar *h = g_compute_checksum_for_data(G_CHECKSUM_SHA256, d->data, d->len);
            g_strlcpy(seg_digest[i], h, 65);
            g_free(h);
        }
        g_byte_array_free(d, TRUE);
    }
}

static void on_trans(qemu_plugin_id_t id, struct qemu_plugin_tb *tb)
{
    (void)id;
    if (failed) {
        return;
    }
    if (!segs_hashed) {
        /* The first block is translated before any guest instruction runs. */
        hash_segments();
        segs_hashed = 1;
    }
    size_t n = qemu_plugin_tb_n_insns(tb);
    for (size_t i = 0; i < n; i++) {
        struct qemu_plugin_insn *in = qemu_plugin_tb_get_insn(tb, i);
        uint64_t va = qemu_plugin_insn_vaddr(in);
        /* Only verified code may run: the executable region, and the
         * guarded code of a harness. Anything else (a third image, code
         * copied to a stack) is covered by no digest. */
        size_t size = qemu_plugin_insn_size(in);
        int verified = contains_insn(flight, va, size) || contains_insn(harness, va, size);
        if (!verified && !failed) {
            fprintf(stderr, "butterfly-cond-trace: code at %#llx is outside the verified code\n", (unsigned long long)va);
            failed = 1;
        }
        qemu_plugin_register_vcpu_mem_cb(in, on_store, QEMU_PLUGIN_CB_NO_REGS, QEMU_PLUGIN_MEM_W, NULL);
        if (planned(va)) {
            qemu_plugin_register_vcpu_insn_exec_cb(in, on_point, QEMU_PLUGIN_CB_R_REGS, (void *)(uintptr_t)va);
        }
    }
}

static void on_init(qemu_plugin_id_t id, unsigned int vcpu)
{
    (void)id;
    vcpu_count++;
    if (vcpu_count > 1 || vcpu != 0) {
        /* v1 measures one vCPU; the producer refuses, not the reader alone. */
        fprintf(stderr, "butterfly-cond-trace: more than one vCPU (vCPU %u): unsupported\n", vcpu);
        failed = 1;
    }
    /* A register handle is opaque and may be NULL (x0's is index 0), so
     * presence is tracked separately, never by testing the handle. */
    int found = 0;
    uint32_t xs = 0;
    GArray *r = qemu_plugin_get_registers();
    for (guint i = 0; i < r->len; i++) {
        qemu_plugin_reg_descriptor *d = &g_array_index(r, qemu_plugin_reg_descriptor, i);
        if (!strcmp(d->name, "cpsr")) { h_cpsr = d->handle; found |= 1; }
        if (!strcmp(d->name, "sp")) { h_sp = d->handle; found |= 2; }
        if (d->name[0] == 'x') {
            char *end = NULL;
            long n = strtol(d->name + 1, &end, 10);
            if (end && *end == 0 && n >= 0 && n <= 30) {
                h_x[n] = d->handle;
                xs |= 1u << n;
            }
        }
    }
    g_array_free(r, TRUE);
    if (found != 3 || xs != 0x7fffffffu) {
        fprintf(stderr, "butterfly-cond-trace: cpsr, sp or x0..x30 not readable (mask %d, x %#x)\n", found, xs);
        failed = 1;
        exit(70);
    }
}

/* `text` as the contents of a JSON string: `"` and `\\` escaped, control
 * characters as \\u00XX (review of ee1261e: a value written as it is could
 * decode to another one, or make the header unreadable). `text` is UTF-8,
 * which the caller has checked. */
static char *json_str(const char *text)
{
    GString *out = g_string_new(NULL);
    for (const unsigned char *c = (const unsigned char *)text; *c; c++) {
        if (*c == '"' || *c == '\\') {
            g_string_append_c(out, '\\');
            g_string_append_c(out, (char)*c);
        } else if (*c < 0x20) {
            g_string_append_printf(out, "\\u%04x", *c);
        } else {
            g_string_append_c(out, (char)*c);
        }
    }
    return g_string_free(out, FALSE);
}

static void on_exit_write(qemu_plugin_id_t id, void *ud)
{
    (void)id;
    (void)ud;
    if (failed || !hashed) {
        /* Nothing ran (or the region could not be read): no trace. */
        fprintf(stderr, "butterfly-cond-trace: no trace written (%s)\n", failed ? "failure" : "no planned instruction executed");
        return;
    }
    GString *segs = g_string_new("[");
    for (int i = 0; i < nsegs; i++) {
        g_string_append_printf(segs, "%s{\"addr\":%llu,\"len\":%llu,\"sha256\":\"%s\"}", i ? "," : "",
                               (unsigned long long)seg_addr[i], (unsigned long long)seg_len[i], seg_digest[i]);
    }
    g_string_append(segs, "]");
    GString *guards = g_string_new("[");
    if (harness.len) {
        g_string_append_printf(guards, "[%llu,%llu]", (unsigned long long)harness.addr, (unsigned long long)harness.len);
    }
    g_string_append(guards, "]");
    char *j_run = json_str(run_id), *j_machine = json_str(machine), *j_cpu = json_str(cpu_model), *j_options = json_str(options);
    GString *h = g_string_new(NULL);
    g_string_append_printf(h,
        "{\"format\":\"butterfly-cond-trace/1\",\"run_id\":\"%s\",\"plan_digest\":\"%s\","
        "\"image_digests\":[[\"text\",\"%s\"]],\"qemu_sha256\":\"%s\",\"machine\":\"%s\",\"cpu\":\"%s\",\"options\":\"%s\",\"plugin_api\":%d,"
        "\"plugin_sha256\":\"%s\",\"vcpus\":%u,\"boundary_addr\":%llu,"
        "\"text_addr\":%llu,\"text_len\":%llu,\"segments\":%s,\"guarded\":%s,\"confined\":true}\n",
        j_run, plan_digest, image_digest, qemu_sha256, j_machine, j_cpu, j_options, qemu_api, plugin_sha256,
        vcpu_count, (unsigned long long)boundary, (unsigned long long)flight.addr, (unsigned long long)flight.len, segs->str, guards->str);
    g_string_free(segs, TRUE);
    g_string_free(guards, TRUE);
    g_free(j_run);
    g_free(j_machine);
    g_free(j_cpu);
    g_free(j_options);
    if ((uint64_t)h->len + records->len + RECORD > max_bytes) {
        fprintf(stderr, "butterfly-cond-trace: no trace written (it would pass %llu bytes, BUTTERFLY_MAX_TRACE_MB)\n", (unsigned long long)max_bytes);
        g_string_free(h, TRUE);
        return;
    }
    GChecksum *ck = g_checksum_new(G_CHECKSUM_SHA256);
    g_checksum_update(ck, (const guchar *)h->str, h->len);
    g_checksum_update(ck, records->data, records->len);
    guint8 digest[32];
    gsize dlen = sizeof digest;
    g_checksum_get_digest(ck, digest, &dlen);
    uint8_t end[RECORD] = {0};
    end[0] = 0xFF;
    put64(end + 8, nrecords);
    memcpy(end + 32, digest, 32);
    FILE *f = fopen(out_path, "wb");
    if (!f || fwrite(h->str, 1, h->len, f) != h->len || fwrite(records->data, 1, records->len, f) != records->len ||
        fwrite(end, 1, RECORD, f) != RECORD || fclose(f) != 0) {
        fprintf(stderr, "butterfly-cond-trace: cannot write %s\n", out_path);
        exit(70);
    }
    g_checksum_free(ck);
    g_string_free(h, TRUE);
}

static char *arg(int argc, char **argv, const char *key)
{
    size_t k = strlen(key);
    for (int i = 0; i < argc; i++) {
        if (!strncmp(argv[i], key, k) && argv[i][k] == '=') {
            return g_strdup(argv[i] + k + 1);
        }
    }
    fprintf(stderr, "butterfly-cond-trace: missing argument %s=\n", key);
    return NULL;
}

/* HEX:decimal, both complete and representable, with a nonempty range. */
static int parse_code_range(const char *s, struct code_range *range)
{
    char *end;
    if (!g_ascii_isxdigit(*s)) {
        return 0;
    }
    errno = 0;
    uint64_t addr = g_ascii_strtoull(s, &end, 16);
    if (errno || *end != ':' || !g_ascii_isdigit(end[1])) {
        return 0;
    }
    uint64_t len = g_ascii_strtoull(end + 1, &end, 10);
    if (errno || *end || !len || len > UINT64_MAX - addr) {
        return 0;
    }
    *range = (struct code_range){addr, len};
    return 1;
}

/* The SHA-256 of the read-only code of one image as it is loaded in this
 * process: the main program, or the image holding `inside`. The bytes are
 * read from memory, so the digest is of what runs; a file replaced at the
 * image's path after it was loaded changes nothing (review of 5127752).
 * - Mach-O: the `__TEXT` segment (header, code and constants).
 * - ELF: every `PT_LOAD` segment that is not writable, in header order,
 *   over its file-backed length.
 * The same bytes can be taken from the file (`trace::loaded_code_sha256`).
 * NULL when the image or its code cannot be found. */
#ifdef __APPLE__
#include <mach-o/loader.h>
static char *loaded_code_sha256(const void *inside)
{
    const struct mach_header_64 *mh = NULL;
    if (inside) {
        Dl_info at;
        if (dladdr(inside, &at)) {
            mh = at.dli_fbase;
        }
    } else {
        for (uint32_t i = 0; i < _dyld_image_count(); i++) {
            const struct mach_header_64 *h = (const struct mach_header_64 *)_dyld_get_image_header(i);
            if (h && h->magic == MH_MAGIC_64 && h->filetype == MH_EXECUTE) {
                mh = h;
                break;
            }
        }
    }
    if (!mh || mh->magic != MH_MAGIC_64) {
        return NULL;
    }
    const struct load_command *lc = (const struct load_command *)(mh + 1);
    for (uint32_t i = 0; i < mh->ncmds; i++, lc = (const struct load_command *)((const char *)lc + lc->cmdsize)) {
        const struct segment_command_64 *seg = (const struct segment_command_64 *)lc;
        /* `__TEXT` is mapped from the start of the file: at the header. */
        if (lc->cmd == LC_SEGMENT_64 && !strcmp(seg->segname, "__TEXT") && seg->fileoff == 0 && seg->filesize == seg->vmsize && seg->vmsize) {
            return g_compute_checksum_for_data(G_CHECKSUM_SHA256, (const guchar *)mh, seg->vmsize);
        }
    }
    return NULL;
}
#else
#include <link.h>
struct code_search {
    const void *inside;
    GChecksum *sum;
    int found;
};

static int hash_image(struct dl_phdr_info *info, size_t size, void *data)
{
    (void)size;
    struct code_search *want = data;
    if (want->found) {
        return 0;
    }
    int ours = !want->inside; /* the first image is the main program */
    for (int i = 0; i < info->dlpi_phnum && !ours; i++) {
        const ElfW(Phdr) *ph = &info->dlpi_phdr[i];
        uintptr_t start = info->dlpi_addr + ph->p_vaddr;
        ours = ph->p_type == PT_LOAD && (uintptr_t)want->inside >= start && (uintptr_t)want->inside - start < ph->p_memsz;
    }
    if (!ours) {
        return 0;
    }
    for (int i = 0; i < info->dlpi_phnum; i++) {
        const ElfW(Phdr) *ph = &info->dlpi_phdr[i];
        if (ph->p_type == PT_LOAD && !(ph->p_flags & PF_W) && ph->p_filesz) {
            g_checksum_update(want->sum, (const guchar *)(info->dlpi_addr + ph->p_vaddr), ph->p_filesz);
            want->found = 1;
        }
    }
    return 1;
}

static char *loaded_code_sha256(const void *inside)
{
    struct code_search want = {inside, g_checksum_new(G_CHECKSUM_SHA256), 0};
    dl_iterate_phdr(hash_image, &want);
    char *hex = want.found ? g_strdup(g_checksum_get_string(want.sum)) : NULL;
    g_checksum_free(want.sum);
    return hex;
}
#endif

/* QEMU's own command line (not the plugin's arguments). It comes from the
 * process, so a caller cannot state another configuration than the one
 * that runs. */
static char **qemu_command_line(int *count)
{
#ifdef __APPLE__
    *count = *_NSGetArgc();
    return g_strdupv(*_NSGetArgv());
#else
    gchar *raw = NULL;
    gsize len = 0;
    if (!g_file_get_contents("/proc/self/cmdline", &raw, &len, NULL)) {
        return NULL;
    }
    GPtrArray *args = g_ptr_array_new();
    for (gsize at = 0; at < len; at += strlen(raw + at) + 1) {
        g_ptr_array_add(args, g_strdup(raw + at));
    }
    *count = (int)args->len;
    g_ptr_array_add(args, NULL);
    g_free(raw);
    return (char **)g_ptr_array_free(args, FALSE);
#endif
}

/* Whether QEMU's argument `arg` is the option `-NAME` or `--NAME`. */
static int is_option(const char *arg, const char *name)
{
    return arg[0] == '-' && (!strcmp(arg + 1, name) || (arg[1] == '-' && !strcmp(arg + 2, name)));
}

/* The QEMU options a run may be launched with (reviews of 76574bc and
 * a454349). Any other option, and any argument that is not an option (QEMU
 * takes one as a disk image), refuses the launch: an option not on this
 * list may change the machine in effect (`-usb` turns on a machine property
 * while `-M` and `-cpu` stay the same).
 * - `-no-user-config` must be given: without it QEMU also reads a default
 *   configuration file, which can add devices or write guest memory
 *   whatever the command line says.
 * - `-M`/`-machine` and `-cpu` are recorded as the machine and the CPU
 *   model (given exactly once, `qemu_option_once`).
 * - Every other option that can change what the guest sees, or give anyone
 *   access to the running guest, is recorded in `options` with its value,
 *   in command-line order with the places of -M and -cpu marked:
 *   `-semihosting`, `-nodefaults`, `-no-reboot`, `-S`, `-nographic` (which
 *   puts a monitor on the standard streams), `-display`, `-monitor` and
 *   `-serial` (each serial port is a device and an input to the guest), and
 *   `-device loader` (see `loader_spec`).
 * - Only `-d` and `-D` (QEMU's own log), `-kernel` (the flight image, whose
 *   bytes the run verifies) and `-plugin` (this plugin, given once, whose
 *   code is measured) are not recorded. */
struct allowed_option {
    const char *name;
    int takes_value;
    int recorded;
};
static const struct allowed_option ALLOWED[] = {
    {"M", 1, 0}, {"machine", 1, 0}, {"cpu", 1, 0}, {"kernel", 1, 0}, {"plugin", 1, 0}, {"d", 1, 0}, {"D", 1, 0},
    {"no-user-config", 0, 0}, {"device", 1, 1}, {"semihosting", 0, 1}, {"nodefaults", 0, 1}, {"no-reboot", 0, 1},
    {"S", 0, 1}, {"nographic", 0, 1}, {"display", 1, 1}, {"monitor", 1, 1}, {"serial", 1, 1}, {NULL, 0, 0},
};

/* The allowed option `arg` spells, if any. */
static const struct allowed_option *option_named(const char *arg)
{
    for (int n = 0; ALLOWED[n].name; n++) {
        if (is_option(arg, ALLOWED[n].name)) {
            return &ALLOWED[n];
        }
    }
    return NULL;
}

/* The value of QEMU's option `a` (or its other spelling `b`), given
 * exactly once. QEMU merges the properties of repeated machine options,
 * and a repeated `-cpu` replaces the first: the settings in effect are
 * then not the one value recorded, so a repeat is refused, not resolved
 * (review of 5127752). Only a plain value can be recorded. */
static char *qemu_option_once(char **args, int count, const char *a, const char *b)
{
    const char *value = NULL;
    int seen = 0;
    for (int i = 1; i < count; i++) {
        /* Another option's value is never an option (`-D -cpu` logs to a
         * file named -cpu): values are skipped as `allowed_options` skips
         * them (review of cb634ae). */
        const struct allowed_option *o = option_named(args[i]);
        if (is_option(args[i], a) || (b && is_option(args[i], b))) {
            seen++;
            value = i + 1 < count ? args[i + 1] : NULL;
        }
        if (o && o->takes_value) {
            i++;
        }
    }
    if (seen != 1 || !value || !*value) {
        return NULL;
    }
    for (const char *c = value; *c; c++) {
        if (!g_ascii_isalnum(*c) && !strchr("_.,=+-", *c)) {
            return NULL;
        }
    }
    return g_strdup(value);
}

static uint64_t le(const guchar *p, int n)
{
    uint64_t v = 0;
    for (int i = n - 1; i >= 0; i--) {
        v = v << 8 | p[i];
    }
    return v;
}

/* Whether `b` is a whole 64-bit little-endian AArch64 ELF executable: its
 * header, every program header, every loadable segment's file bytes, its
 * section headers (none, or an ordinary table) and every section's bytes lie
 * inside it, and it has a loadable segment (review of a126087: the loader
 * also takes U-Boot images, Intel HEX and raw files, which a digest of the
 * file does not tie to where they are loaded). */
static int whole_elf(const guchar *b, gsize len)
{
    if (len < 64 || memcmp(b, "\177ELF", 4) || b[4] != 2 || b[5] != 1 || le(b + 18, 2) != 183 || le(b + 16, 2) != 2) {
        return 0;
    }
    uint64_t phoff = le(b + 32, 8), phentsize = le(b + 54, 2), phnum = le(b + 56, 2);
    if (phentsize != 56 || phnum == 0 || phoff > len || phnum * 56 > len - phoff) {
        return 0;
    }
    /* The section headers too, when there are any: a file cut short is
     * refused whatever part it lost. */
    uint64_t shoff = le(b + 40, 8), shentsize = le(b + 58, 2), shnum = le(b + 60, 2), shstrndx = le(b + 62, 2);
    /* No section headers at all (offset, count and string-table index all
     * 0), or an ordinary table. Not the extended numbering, where a count
     * of 0 or an index of 0xffff with a table present stands for a value in
     * section 0 (review of 6961f01), and not a count or index without a
     * table: either would leave sections unchecked. */
    /* An ordinary count is below 0xff00 (SHN_LORESERVE): the ELF ABI has
     * larger counts use the extended numbering (review of 1fdf9b0). */
    if (shoff == 0 ? (shnum != 0 || shstrndx != 0) : (shnum == 0 || shnum >= 0xff00 || shstrndx >= shnum)) {
        return 0;
    }
    if (shoff != 0 && (shentsize != 64 || shoff > len || shnum * 64 > len - shoff)) {
        return 0;
    }
    /* And every section's own file bytes (review of ee1261e), except one
     * that occupies none (SHT_NOBITS, such as .bss) or is empty. */
    for (uint64_t i = 0; shoff != 0 && i < shnum; i++) {
        const guchar *sh = b + shoff + i * 64;
        uint64_t type = le(sh + 4, 4), off = le(sh + 24, 8), size = le(sh + 32, 8);
        if (type != 8 && size != 0 && (off > len || size > len - off)) {
            return 0;
        }
    }
    int loads = 0;
    for (uint64_t i = 0; i < phnum; i++) {
        const guchar *ph = b + phoff + i * 56;
        if (le(ph, 4) != 1) {
            continue;
        }
        uint64_t off = le(ph + 8, 8), filesz = le(ph + 32, 8), memsz = le(ph + 40, 8);
        if (off > len || filesz > len - off || filesz > memsz) {
            return 0;
        }
        loads++;
    }
    return loads > 0;
}

/* The SHA-256 of the file at `path` when it is a whole AArch64 ELF
 * executable (`whole_elf`), or NULL. */
static char *elf_digest(const char *path)
{
    gchar *bytes = NULL;
    gsize len = 0;
    if (!g_file_get_contents(path, &bytes, &len, NULL)) {
        return NULL;
    }
    char *hex = whole_elf((const guchar *)bytes, len) ? g_compute_checksum_for_data(G_CHECKSUM_SHA256, (const guchar *)bytes, len) : NULL;
    g_free(bytes);
    return hex;
}

/* The properties of a QEMU option value `a=1,b=2`, where `,,` stands for a
 * comma in a value. NULL when one has no `=` or an empty name. */
static GPtrArray *properties(const char *value)
{
    GPtrArray *out = g_ptr_array_new_with_free_func(g_free);
    GString *cur = g_string_new(NULL);
    for (const char *c = value;; c++) {
        if (*c == ',' && c[1] == ',') {
            g_string_append_c(cur, ',');
            c++;
            continue;
        }
        if (*c == ',' || !*c) {
            const char *eq = strchr(cur->str, '=');
            if (!eq || eq == cur->str) {
                g_string_free(cur, TRUE);
                g_ptr_array_free(out, TRUE);
                return NULL;
            }
            g_ptr_array_add(out, g_strdup(cur->str));
            g_string_truncate(cur, 0);
            if (!*c) {
                break;
            }
            continue;
        }
        g_string_append_c(cur, *c);
    }
    g_string_free(cur, TRUE);
    return out;
}

/* `-device loader` loads a whole AArch64 ELF executable at its own
 * addresses (`file`, checked by `whole_elf`),
 * and may start a CPU at its entry (`cpu-num`). Recorded as
 * `loader:cpu-num=N+file=sha256:<digest of the file>`. Not `addr`,
 * `force-raw` or `data`: a blob at an address, a start anywhere, or bytes
 * written into guest memory, none of which a digest covers. NULL for any
 * other device or property, or a file that cannot be read. */
static char *loader_spec(const char *value)
{
    if (strncmp(value, "loader,", 7)) {
        return NULL;
    }
    GPtrArray *props = properties(value + 7);
    if (!props) {
        return NULL;
    }
    char *file = NULL, *cpu = NULL;
    int ok = props->len > 0;
    for (guint i = 0; i < props->len && ok; i++) {
        char *p = g_ptr_array_index(props, i);
        if (!strncmp(p, "file=", 5) && !file && p[5]) {
            file = p + 5;
        } else if (!strncmp(p, "cpu-num=", 8) && !cpu && p[8] && strspn(p + 8, "0123456789") == strlen(p + 8)) {
            cpu = p + 8;
        } else {
            ok = 0;
        }
    }
    char *digest = ok && file ? elf_digest(file) : NULL;
    char *spec = digest ? g_strdup_printf("loader:%s%s%sfile=sha256:%s", cpu ? "cpu-num=" : "", cpu ? cpu : "", cpu ? "+" : "", digest) : NULL;
    g_free(digest);
    g_ptr_array_free(props, TRUE);
    return spec;
}

/* Check QEMU's command line against ALLOWED. On success, the recorded
 * options in command-line order, joined by `;` (possibly empty); otherwise NULL, with
 * `why` set to what was refused. */
static char *allowed_options(char **args, int count, char **why)
{
    GPtrArray *recorded = g_ptr_array_new_with_free_func(g_free);
    GHashTable *seen = g_hash_table_new(g_str_hash, g_str_equal);
    int plugins = 0, no_user_config = 0;
    for (int i = 1; i < count && !*why; i++) {
        const struct allowed_option *o = option_named(args[i]);
        if (!o) {
            *why = g_strdup_printf("QEMU argument %s is not an option this configuration may be launched with", args[i]);
            break;
        }
        const char *value = o->takes_value ? (i + 1 < count ? args[++i] : NULL) : "";
        if (!value) {
            *why = g_strdup_printf("QEMU option -%s has no value", o->name);
        } else if (o->recorded && !g_hash_table_add(seen, (gpointer)o->name)) {
            /* QEMU gives repeated options meaning by their order (the
             * first -serial is the first serial port), which a sorted
             * record would lose (review of a126087): each at most once. */
            *why = g_strdup_printf("QEMU option -%s is given more than once", o->name);
        } else if (!g_utf8_validate(value, -1, NULL)) {
            *why = g_strdup_printf("QEMU option -%s: its value is not UTF-8 and cannot be recorded", o->name);
        } else if (o->recorded && strchr(value, ';')) {
            *why = g_strdup_printf("QEMU option -%s %s: a value with `;` cannot be recorded", o->name, value);
        } else if (!strcmp(o->name, "plugin") && ++plugins > 1) {
            *why = g_strdup("more than one QEMU plugin is loaded");
        } else if (!strcmp(o->name, "no-user-config")) {
            no_user_config = 1;
        } else if (!strcmp(o->name, "device")) {
            char *spec = loader_spec(value);
            if (spec) {
                g_ptr_array_add(recorded, spec);
            } else {
                *why = g_strdup_printf("QEMU device %s: only `loader` with file (a whole AArch64 ELF executable) and cpu-num is allowed", value);
            }
        } else if (o->recorded) {
            g_ptr_array_add(recorded, o->takes_value ? g_strdup_printf("%s:%s", o->name, value) : g_strdup(o->name));
        } else if (!strcmp(o->name, "M") || !strcmp(o->name, "machine") || !strcmp(o->name, "cpu")) {
            /* Where the machine and the CPU come in that order; their values
             * are recorded apart. */
            g_ptr_array_add(recorded, g_strdup(!strcmp(o->name, "cpu") ? "cpu" : "M"));
        }
    }
    /* -display and -nographic both set the display, the later one winning
     * (review of ee1261e): the sorted record cannot say which came last,
     * so the two are not given together. */
    if (!*why && g_hash_table_contains(seen, "display") && g_hash_table_contains(seen, "nographic")) {
        *why = g_strdup("QEMU options -display and -nographic are given together; which takes effect depends on their order");
    }
    g_hash_table_destroy(seen);
    if (!*why && !no_user_config) {
        *why = g_strdup("QEMU is launched without -no-user-config, so it also reads its default configuration file");
    }
    if (*why) {
        g_ptr_array_free(recorded, TRUE);
        return NULL;
    }
    /* In command-line order, not sorted (review of 6961f01): QEMU applies
     * its options in order, and a later one can override a property an
     * earlier one set (-M virt,graphics=on then -nographic leaves graphics
     * off; the other way round, on). Launches that order them differently
     * have different records, whatever their effect. */
    g_ptr_array_add(recorded, NULL);
    char *joined = g_strjoinv(";", (char **)recorded->pdata);
    g_ptr_array_free(recorded, TRUE);
    return joined;
}

/* Measure the configuration. Returns 0 when every part is established. */
static int measure_configuration(const qemu_info_t *info)
{
    int count = 0;
    char **args = qemu_command_line(&count);
    char *other = NULL;
    options = args ? allowed_options(args, count, &other) : NULL;
    qemu_api = info->version.cur;
    qemu_sha256 = loaded_code_sha256(NULL);
    plugin_sha256 = loaded_code_sha256((const void *)measure_configuration);
    machine = args ? qemu_option_once(args, count, "M", "machine") : NULL;
    cpu_model = args ? qemu_option_once(args, count, "cpu", NULL) : NULL;
    if (other) {
        fprintf(stderr, "butterfly-cond-trace: %s: the machine in effect cannot be established\n", other);
        g_free(other);
    }
    g_strfreev(args);
    if (!options || !qemu_sha256 || !plugin_sha256 || !machine || !cpu_model) {
        fprintf(stderr, "butterfly-cond-trace: the configuration cannot be established (QEMU code %s, plugin code %s, machine %s, cpu %s; each of -M/-machine and -cpu exactly once)\n",
                qemu_sha256 ? "hashed" : "not found", plugin_sha256 ? "hashed" : "not found", machine ? machine : "not established", cpu_model ? cpu_model : "not established");
        return -1;
    }
    return 0;
}

QEMU_PLUGIN_EXPORT int qemu_plugin_install(qemu_plugin_id_t id, const qemu_info_t *info, int argc, char **argv)
{
    if (info->version.cur < 6) {
        fprintf(stderr, "butterfly-cond-trace: plugin API %d < 6\n", info->version.cur);
        return -1;
    }
    char *plan = arg(argc, argv, "plan"), *b = arg(argc, argv, "boundary");
    out_path = arg(argc, argv, "out");
    run_id = arg(argc, argv, "run");
    if (run_id && !g_utf8_validate(run_id, -1, NULL)) {
        fprintf(stderr, "butterfly-cond-trace: run= is not UTF-8\n");
        return -1;
    }
    if (measure_configuration(info)) {
        return -1;
    }
    {
        /* The ceiling is the ingest's: BUTTERFLY_MAX_TRACE_MB, or 256 when
         * it is not set. The optional argument `max_mb=N` can only lower
         * it, so the writer never allows what the ingest of the same
         * environment refuses. */
        /* Every max_mb= lowers it, and each is a plain decimal number: a
         * sign or a value past the range is refused, not wrapped (review
         * of cb634ae). */
        const char *env = getenv("BUTTERFLY_MAX_TRACE_MB");
        unsigned long long n = 0;
        for (int i = -1; i < argc; i++) {
            const char *given = i < 0 ? (env ? env : "256") : (!strncmp(argv[i], "max_mb=", 7) ? argv[i] + 7 : NULL);
            if (!given) {
                continue;
            }
            char *end = NULL;
            errno = 0;
            unsigned long long v = g_ascii_isdigit(*given) ? g_ascii_strtoull(given, &end, 10) : 0;
            if (!v || errno || *end || v > (1ull << 40)) {
                fprintf(stderr, "butterfly-cond-trace: bad trace limit %s (whole megabytes, at least 1)\n", given);
                return -1;
            }
            n = (n == 0 || v < n) ? v : n;
        }
        max_bytes = n << 20;
        /* The records are held in one GByteArray, whose length is a guint:
         * a larger limit is lowered to what it can hold, so a long run is
         * refused, not aborted (review of cb634ae). */
        if (max_bytes > (uint64_t)G_MAXUINT) {
            max_bytes = (uint64_t)G_MAXUINT;
        }
    }
    if (!plan || !b || !out_path || !run_id) {
        return -1;
    }
    {
        /* Complete and representable, as a code range's address is (review
         * of cb634ae). */
        char *end = NULL;
        errno = 0;
        boundary = g_ascii_isxdigit(*b) ? g_ascii_strtoull(b, &end, 16) : 0;
        if (!end || errno || *end) {
            fprintf(stderr, "butterfly-cond-trace: boundary=HEX, not %s\n", b);
            return -1;
        }
    }
    struct code_range requested_flight = {0}, requested_harness = {0};
    for (int i = 0; i < argc; i++) {
        int is_text = g_str_has_prefix(argv[i], "text=");
        if (is_text || g_str_has_prefix(argv[i], "guard=")) {
            struct code_range *requested = is_text ? &requested_flight : &requested_harness;
            if (requested->len) {
                failed = 1;
            }
            if (!parse_code_range(strchr(argv[i], '=') + 1, requested)) {
                fprintf(stderr, "butterfly-cond-trace: invalid code range %s\n", argv[i]);
                return -1;
            }
            continue;
        }
        if (strncmp(argv[i], "seg=", 4)) {
            continue;
        }
        char *end = NULL, *s = argv[i] + 4;
        if (nsegs >= MAXSEGS) {
            fprintf(stderr, "butterfly-cond-trace: more than %d segments\n", MAXSEGS);
            return -1;
        }
        (void)end;
        /* As a code range: complete, representable and nonempty (review of
         * cb634ae). */
        struct code_range seg;
        if (!parse_code_range(s, &seg)) {
            fprintf(stderr, "butterfly-cond-trace: seg=HEX:LEN, not %s\n", argv[i]);
            return -1;
        }
        seg_addr[nsegs] = seg.addr;
        seg_len[nsegs] = seg.len;
        nsegs++;
    }
    gchar *contents = NULL;
    gsize len = 0;
    if (!g_file_get_contents(plan, &contents, &len, NULL)) {
        fprintf(stderr, "butterfly-cond-trace: cannot read %s\n", plan);
        return -1;
    }
    plan_digest = g_compute_checksum_for_data(G_CHECKSUM_SHA256, (const guchar *)contents, len);
    gchar **lines = g_strsplit(contents, "\n", -1);
    for (int i = 0; lines[i]; i++) {
        const char *flight_key = "# flight-text ", *harness_key = "# harness-text ";
        if (g_str_has_prefix(lines[i], flight_key) || g_str_has_prefix(lines[i], harness_key)) {
            int is_flight = g_str_has_prefix(lines[i], flight_key);
            struct code_range *range = is_flight ? &flight : &harness;
            if (range->len || !parse_code_range(lines[i] + strlen(is_flight ? flight_key : harness_key), range)) {
                fprintf(stderr, "butterfly-cond-trace: invalid or repeated plan range %s\n", lines[i]);
                return -1;
            }
            continue;
        }
        if (lines[i][0] == '#') {
            continue; /* `# semantic <digest>`: hashed with the file, not a point */
        }
        if (!lines[i][0]) {
            continue;
        }
        if (npts >= MAXPTS) {
            fprintf(stderr, "butterfly-cond-trace: more than %d plan points\n", MAXPTS);
            return -1;
        }
        /* Strict: `HEX` or `HEX xN` (0 <= N <= 30), nothing else. */
        char *rest = NULL;
        pts[npts] = strtoull(lines[i], &rest, 16);
        pt_reg[npts] = 0;
        if (rest == lines[i]) {
            fprintf(stderr, "butterfly-cond-trace: bad plan line %s\n", lines[i]);
            return -1;
        }
        if (*rest) {
            char *end = NULL;
            long n = (rest[0] == ' ' && rest[1] == 'x') ? strtol(rest + 2, &end, 10) : -1;
            if (n < 0 || n > 30 || !end || end == rest + 2 || *end) {
                fprintf(stderr, "butterfly-cond-trace: bad register in plan line %s\n", lines[i]);
                return -1;
            }
            pt_reg[npts] = (uint8_t)n;
        }
        npts++;
    }
    if (failed || !requested_flight.len || flight.addr != requested_flight.addr || flight.len != requested_flight.len ||
        harness.addr != requested_harness.addr || harness.len != requested_harness.len) {
        fprintf(stderr, "butterfly-cond-trace: the executable ranges differ from the plan\n");
        failed = 1;
    }
    g_strfreev(lines);
    g_free(contents);
    records = g_byte_array_new();
    qemu_plugin_register_vcpu_init_cb(id, on_init);
    qemu_plugin_register_vcpu_tb_trans_cb(id, on_trans);
    qemu_plugin_register_atexit_cb(id, on_exit_write, NULL);
    return 0;
}
