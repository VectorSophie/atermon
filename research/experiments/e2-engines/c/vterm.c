// libvterm 0.3.x adapter (Ubuntu libvterm-dev).
#define ENGINE_NAME "libvterm-0.3.3"
#include <vterm.h>
#include "common.h"

struct Eng {
  VTerm *vt;
  VTermScreen *scr;
  int rows, cols, alt;
};

static int on_prop(VTermProp p, VTermValue *v, void *u) {
  if (p == VTERM_PROP_ALTSCREEN) ((Eng *)u)->alt = v->boolean;
  return 1;
}
static VTermScreenCallbacks cbs = {.settermprop = on_prop};

static Eng *eng_new(int cols, int rows) {
  Eng *e = calloc(1, sizeof *e);
  e->rows = rows;
  e->cols = cols;
  e->vt = vterm_new(rows, cols);
  vterm_set_utf8(e->vt, 1);
  e->scr = vterm_obtain_screen(e->vt);
  vterm_screen_set_callbacks(e->scr, &cbs, e);
  vterm_screen_enable_altscreen(e->scr, 1);
  vterm_screen_reset(e->scr, 1);
  return e;
}
static void eng_free(Eng *e) { vterm_free(e->vt); free(e); }
static void eng_feed(Eng *e, const uint8_t *b, size_t n) { vterm_input_write(e->vt, (const char *)b, n); }

static void eng_shot(Eng *e, Shot *s) {
  s->rows = calloc(e->rows, sizeof(char *));
  s->nrows = e->rows;
  for (int r = 0; r < e->rows; r++) {
    char *buf = malloc(e->cols * 4 * VTERM_MAX_CHARS_PER_CELL + 1), *p = buf;
    for (int c = 0; c < e->cols;) {
      VTermScreenCell cell;
      vterm_screen_get_cell(e->scr, (VTermPos){r, c}, &cell);
      if (!cell.chars[0]) *p++ = ' ';
      for (int i = 0; i < VTERM_MAX_CHARS_PER_CELL && cell.chars[i]; i++) put_utf8(&p, cell.chars[i]);
      c += cell.width > 0 ? cell.width : 1;
    }
    *p = 0;
    rtrim(buf);
    s->rows[r] = buf;
  }
  VTermPos pos;
  vterm_state_get_cursorpos(vterm_obtain_state(e->vt), &pos);
  s->cy = pos.row;
  s->cx = pos.col;
  s->alt = e->alt;
}
static size_t eng_serialize(Eng *e, uint8_t **out) { (void)e; (void)out; return 0; }
static size_t eng_native_snapshot_len(Eng *e) { (void)e; return 0; }
