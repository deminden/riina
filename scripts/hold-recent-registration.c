/* Pause only the isolated test player's resolution of the named fixture. */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <fcntl.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static int marker_path(char output[PATH_MAX], const char *fixture, const char *marker) {
    const char *separator = strrchr(fixture, '/');
    if (separator == NULL) {
        return 0;
    }
    int length = snprintf(output, PATH_MAX, "%.*s/privacy.%s", (int)(separator - fixture), fixture, marker);
    return length > 0 && length < PATH_MAX;
}

static int create_marker(const char *fixture, const char *name) {
    char path[PATH_MAX];
    if (!marker_path(path, fixture, name)) {
        return 0;
    }
    int file = open(path, O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC, 0600);
    if (file < 0) {
        return 0;
    }
    close(file);
    return 1;
}

char *realpath(const char *filename, char *resolved) {
    char *(*resolve)(const char *, char *) = dlsym(RTLD_NEXT, "realpath");
    const char *fixture = getenv("RIINA_RECENT_TEST_PATH");
    char release[PATH_MAX];
    if (fixture && filename && strcmp(fixture, filename) == 0
        && marker_path(release, fixture, "release") && create_marker(fixture, "resolving")) {
        const struct timespec delay = {0, 20000000};
        for (int attempt = 0; attempt < 750 && access(release, F_OK) != 0; ++attempt) {
            nanosleep(&delay, NULL);
        }
    }
    return resolve(filename, resolved);
}

int g_settings_get_boolean(void *settings, const char *key) {
    int (*get_boolean)(void *, const char *) = dlsym(RTLD_NEXT, "g_settings_get_boolean");
    int value = get_boolean(settings, key);
    const char *fixture = getenv("RIINA_RECENT_TEST_PATH");
    char release[PATH_MAX];
    if (!value && fixture && strcmp(key, "remember-recent-files") == 0
        && marker_path(release, fixture, "release") && access(release, F_OK) == 0) {
        create_marker(fixture, "rechecked-off");
    }
    return value;
}
