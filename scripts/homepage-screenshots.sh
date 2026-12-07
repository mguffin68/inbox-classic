#!/usr/bin/env bash
# Puts the screenshots of the three UI end-to-end tests on the homepage (../inboxclassic.com/img/<platform>/): the
# Windows ones of build/ui-e2e (scripts/win-ui-e2e.sh) cropped to the window, without the invisible borders Windows
# draws for resizing; the Mac ones of build/ui-e2e-mac (scripts/mac-ui-e2e.sh) at the size of the page, from the
# Retina pictures; the Linux ones of build/ui-e2e-linux (scripts/linux-ui-e2e.sh) as they are. Run the tests first,
# then this, when a window the homepage shows changed; the page chooses the visitor's platform. Needs ImageMagick.
#
#   scripts/homepage-screenshots.sh [platform...]     windows, mac, linux; all three without
#
# WINDOWS_SHOTS, MAC_SHOTS and LINUX_SHOTS name another directory to take a platform's screenshots from, such as a
# downloaded CI artifact (gh run download <run> -n ui-e2e -D build/ci-ui-e2e), but not for the Mac, whose CI pictures
# are 1x. CI's Windows runner has an English regional format, where a build machine's own may write the dates in
# another language.
set -euo pipefail
cd "$(dirname "$0")/.."
HOMEPAGE=${HOMEPAGE:-../inboxclassic.com}
# the screenshots the page shows; read-1c-html-dark is the main window the page shows while it is dark
SHOTS=(read-1-html read-1c-html-dark account-1-form find-2-every-folder all-inboxes-3-accounts pictures-4-list write-5-new write-31-encrypt agents-4-send bounce-1-failed otp-1-card)
platforms=("$@")
[ ${#platforms[@]} -gt 0 ] || platforms=(windows mac linux)

for platform in "${platforms[@]}"; do
    case "$platform" in
        windows) from=${WINDOWS_SHOTS:-build/ui-e2e} ;;
        mac) from=${MAC_SHOTS:-build/ui-e2e-mac} ;;
        linux) from=${LINUX_SHOTS:-build/ui-e2e-linux} ;;
        *) echo "no platform $platform" >&2; exit 1 ;;
    esac
    # the Mac ones are halved from Retina pictures; CI's runner has no Retina screen, and its 1x pictures halved come
    # out blurry on the page
    if [ "$platform" = mac ] && [ -f "$from/read-1-html.png" ] &&
        [ "$(magick identify -format '%w' "$from/read-1-html.png")" -lt 1600 ]; then
        echo "$from has no Retina pictures (CI's are 1x): run scripts/mac-ui-e2e.sh on this Mac and use its" >&2
        exit 1
    fi
    mkdir -p "$HOMEPAGE/img/$platform"
    for shot in "${SHOTS[@]}"; do
        source="$from/$shot.png"
        [ -f "$source" ] || { echo "$source is missing: run that platform's UI test first" >&2; exit 1; }
        target="$HOMEPAGE/img/$platform/$shot.png"
        case "$platform" in
            windows)
                # 7 pixels of resize border at the left, the right and the bottom (the send question has one too, as it
                # can be resized) and the window's one pixel edge all round, which Windows 11 draws see-through over the
                # desktop (the page draws its own); the desktop in the rounded corners made transparent; then the
                # compose window down to its fields and the start of the text, as the page has room for
                size=$(magick identify -format '%wx%h' "$source")
                width=$((${size%x*} - 16))
                height=$((${size#*x} - 9))
                crop=""
                { [ "$shot" = write-5-new ] || [ "$shot" = write-31-encrypt ]; } && crop="-crop x400+0+0 +repage"
                magick "$source" -crop "${width}x${height}+8+1" +repage \
                    \( +clone -alpha extract -fill black -colorize 100 -fill white \
                    -draw "roundrectangle 0,0 $((width - 1)),$((height - 1)) 7,7" \) \
                    -alpha off -compose CopyOpacity -composite $crop -strip "$target"
                ;;
            mac)
                # the compose window, as on Windows, down to its fields and the start of the text
                crop=""
                { [ "$shot" = write-5-new ] || [ "$shot" = write-31-encrypt ]; } && crop="-crop x400+0+0 +repage"
                # the Retina pictures are 16 bits a channel, the page needs 8
                magick "$source" -resize 50% $crop -depth 8 -strip "$target"
                ;;
            linux)
                crop=""
                { [ "$shot" = write-5-new ] || [ "$shot" = write-31-encrypt ]; } && crop="-crop x400+0+0 +repage"
                # the account form and the send confirmation are dialogs over the dimmed main window: the dialog alone,
                # found as the one bright area, so that a change in the window's or the dialog's size needs nothing here
                if [ "$shot" = account-1-form ] || [ "$shot" = agents-4-send ]; then
                    crop="-crop $(magick "$source" -colorspace gray -threshold 93% -morphology Open Square:3 -format '%@' info:) +repage"
                fi
                magick "$source" $crop -strip "$target"
                ;;
        esac
        # the search results: the window down to the header of the message shown, without the empty rest of its pane
        if [ "$shot" = find-2-every-folder ]; then
            magick "$target" -gravity North -crop 100%x53%+0+0 +repage "$target"
        fi
        # the bounce explanation: the window down to the end of what to do, without the server's words under Details
        if [ "$shot" = bounce-1-failed ]; then
            case "$platform" in
                windows) height=646 ;;
                *) height=618 ;;
            esac
            magick "$target" -crop "x$height+0+0" +repage "$target"
        fi
        echo "$target $(magick identify -format '%wx%h' "$target")"
    done
done
