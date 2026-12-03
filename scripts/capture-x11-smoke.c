#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <stdio.h>
#include <stdlib.h>

int main(void) {
    Display *display = XOpenDisplay(NULL);
    if (display == NULL) {
        fputs("Could not connect to the private X11 display\n", stderr);
        return EXIT_FAILURE;
    }
    Screen *screen = DefaultScreenOfDisplay(display);
    unsigned int width = (unsigned int)WidthOfScreen(screen);
    unsigned int height = (unsigned int)HeightOfScreen(screen);
    XImage *image = XGetImage(display, RootWindowOfScreen(screen), 0, 0,
                              width, height, AllPlanes, ZPixmap);
    int status = EXIT_FAILURE;
    if (image != NULL) {
        if (image->red_mask == 0xff0000 && image->green_mask == 0x00ff00
                && image->blue_mask == 0x0000ff) {
            printf("P6\n%u %u\n255\n", width, height);
            for (unsigned int y = 0; y < height; ++y) {
                for (unsigned int x = 0; x < width; ++x) {
                    unsigned long pixel = XGetPixel(image, x, y);
                    putchar((pixel >> 16) & 0xff);
                    putchar((pixel >> 8) & 0xff);
                    putchar(pixel & 0xff);
                }
            }
            status = fflush(stdout) == 0 && !ferror(stdout) ? EXIT_SUCCESS : EXIT_FAILURE;
        }
        XDestroyImage(image);
    }
    XCloseDisplay(display);
    if (status != EXIT_SUCCESS) {
        fputs("Could not capture the private 24-bit X11 desktop as RGB\n", stderr);
    }
    return status;
}
