FROM node:22-alpine

WORKDIR /app

ENV NODE_ENV=production
ENV PORT=8102
ENV HOST=0.0.0.0
ENV UPDATES_DIR=/data/updates
ENV WEB_UPSTREAM=http://seaowweb:8101

COPY handler.mjs ./handler.mjs
COPY server.mjs ./server.mjs

EXPOSE 8102

USER node

CMD ["node", "server.mjs"]
