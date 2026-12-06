#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <glib.h>
#include <qemu-plugin.h>
QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;
static uint64_t pts[16]; static int npts;
static struct qemu_plugin_register *h_cpsr, *h_x0, *h_x1;
static int hashed;
static uint32_t rd32(struct qemu_plugin_register *h){ GByteArray *b=g_byte_array_new(); qemu_plugin_read_register(h,b); uint32_t v=0; memcpy(&v,b->data,b->len<4?b->len:4); g_byte_array_free(b,TRUE); return v; }
static void cb(unsigned int vcpu, void *ud){
  uint64_t pc=(uint64_t)(uintptr_t)ud;
  if(!hashed){ hashed=1; GByteArray *d=g_byte_array_new();
     enum qemu_plugin_hwaddr_operation_result r=qemu_plugin_read_memory_hwaddr(0x400800e0,d,8);
     printf("hwaddr read res=%d bytes=%02x%02x%02x%02x%02x%02x%02x%02x\n",r,d->data[0],d->data[1],d->data[2],d->data[3],d->data[4],d->data[5],d->data[6],d->data[7]);
     GByteArray *e=g_byte_array_new(); bool ok=qemu_plugin_read_memory_vaddr(0x400800e0,e,8); printf("vaddr read ok=%d len=%u\n",ok,e->len); }
  uint32_t c=rd32(h_cpsr);
  printf("pc=%llx cpsr=%08x NZCV=%x EL=%u SPSel=%u x0=%d x1=%d\n",(unsigned long long)pc,c,c>>28,(c>>2)&3,c&1,(int)rd32(h_x0),(int)rd32(h_x1));
}
static void trans(qemu_plugin_id_t id, struct qemu_plugin_tb *tb){
  size_t n=qemu_plugin_tb_n_insns(tb);
  for(size_t i=0;i<n;i++){ struct qemu_plugin_insn *in=qemu_plugin_tb_get_insn(tb,i); uint64_t va=qemu_plugin_insn_vaddr(in);
    for(int k=0;k<npts;k++) if(pts[k]==va) qemu_plugin_register_vcpu_insn_exec_cb(in,cb,QEMU_PLUGIN_CB_R_REGS,(void*)(uintptr_t)va); }
}
static void init(qemu_plugin_id_t id, unsigned int vcpu){
  GArray *r=qemu_plugin_get_registers();
  for(guint i=0;i<r->len;i++){ qemu_plugin_reg_descriptor *d=&g_array_index(r,qemu_plugin_reg_descriptor,i);
    if(!strcmp(d->name,"cpsr")) h_cpsr=d->handle; if(!strcmp(d->name,"x0")) h_x0=d->handle; if(!strcmp(d->name,"x1")) h_x1=d->handle;
    if(i<40 || strstr(d->name,"nzcv")||strstr(d->name,"NZCV")||strstr(d->name,"fpsr")) fprintf(stderr,"%s%s",d->name,i%12==11?"\n":" "); }
  fprintf(stderr,"\nnregs=%u cpsr=%p\n",r->len,(void*)h_cpsr);
}
static void discon(qemu_plugin_id_t id, unsigned int v, enum qemu_plugin_discon_type t, uint64_t f, uint64_t to){ printf("discon type=%d from=%llx to=%llx\n",t,(unsigned long long)f,(unsigned long long)to); }
QEMU_PLUGIN_EXPORT int qemu_plugin_install(qemu_plugin_id_t id, const qemu_info_t *info, int argc, char **argv){
  printf("plugin API min=%d cur=%d target=%s system=%d\n",info->version.min,info->version.cur,info->target_name,info->system_emulation);
  for(int i=0;i<argc;i++) if(!strncmp(argv[i],"pt=",3)) pts[npts++]=strtoull(argv[i]+3,0,16);
  qemu_plugin_register_vcpu_init_cb(id,init); qemu_plugin_register_vcpu_tb_trans_cb(id,trans);
  qemu_plugin_register_vcpu_discon_cb(id,QEMU_PLUGIN_DISCON_ALL,discon); return 0; }
