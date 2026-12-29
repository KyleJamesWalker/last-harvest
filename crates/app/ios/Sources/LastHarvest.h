// The game's side of the iOS app, in crates/app/src/ios.rs. Call everything from the main thread.
#include <stdbool.h>
#include <stdint.h>

// Gamepad buttons by position, as on an Xbox pad.
enum {
    LH_UP = 1 << 0,
    LH_DOWN = 1 << 1,
    LH_LEFT = 1 << 2,
    LH_RIGHT = 1 << 3,
    LH_A = 1 << 4,
    LH_B = 1 << 5,
    LH_X = 1 << 6,
    LH_Y = 1 << 7,
    LH_L1 = 1 << 8,
    LH_R1 = 1 << 9,
    LH_START = 1 << 10,
    LH_SELECT = 1 << 11,
    LH_L2 = 1 << 12,
    LH_R2 = 1 << 13,
};

// Loads the game's data from `pack` and the save from `home`; screenshots go to `shots`. Paths and the language tag
// are UTF-8.
bool lh_start(const char *pack, const char *home, const char *shots, const char *language);
// Makes the renderer, with the app's OpenGL ES 3 context current. Again after the context is lost.
bool lh_gl_start(void);
// Phases: 0 down, 1 moved, 2 lifted. `x` and `y` are in the drawable's pixels.
void lh_touch(int32_t phase, int32_t finger, float x, float y);
// Each connected gamepad's state, before every frame; one not named since the last frame is gone.
void lh_pad(uint32_t id, const char *name, uint32_t held, float x, float y, float look);
// Plays and draws one frame into the bound framebuffer, `width` by `height` pixels.
void lh_frame(int32_t width, int32_t height);
// The frames a second the player asked for.
uint32_t lh_frame_rate(void);
bool lh_rumbling(void);
// The app left the screen, or came back to it.
void lh_pause(void);
void lh_resume(void);
