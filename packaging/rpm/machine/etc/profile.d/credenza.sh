# At the first console the machine is Credenza.
if [ "$(tty)" = /dev/tty1 ] && [ "$(id -un)" = credenza ]; then
    /usr/lib/credenza/start
fi
