FROM alpine:3

RUN apk add --no-cache curl ca-certificates

COPY updater.sh /usr/local/bin/updater.sh
RUN chmod 755 /usr/local/bin/updater.sh

ENTRYPOINT ["/usr/local/bin/updater.sh"]
