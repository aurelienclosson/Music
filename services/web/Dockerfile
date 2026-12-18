FROM node:22-alpine

WORKDIR /app

ENV NODE_ENV=production
ENV PORT=8101
ENV HOST=0.0.0.0

COPY handler.mjs ./handler.mjs
COPY server.mjs ./server.mjs

EXPOSE 8101

USER node

CMD ["node", "server.mjs"]
