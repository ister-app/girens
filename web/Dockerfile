# The page of Girens behind nginx. Built from `web/dist`, which
# `npm run build` makes (see README.md):
#
#     docker build -f web/Dockerfile -t girens web
#
# and reached on port 8080.
FROM docker.io/nginx/nginx-unprivileged:1.31.11-alpine

# The packages of the base, which is only built again now and then.
USER root
RUN apk upgrade --no-cache
USER 101

LABEL org.opencontainers.image.source="https://github.com/ister-app/girens"
LABEL org.opencontainers.image.licenses="GPL-3.0-or-later"

COPY dist /usr/share/nginx/html
COPY nginx/default.conf /etc/nginx/conf.d/default.conf

EXPOSE 8080

CMD ["nginx", "-g", "daemon off;"]
