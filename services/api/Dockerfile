FROM node:22-alpine

WORKDIR /app

ENV NODE_ENV=production
ENV PORT=8104
ENV HOST=0.0.0.0
ENV SQLITE_PATH=/data/connect.sqlite3

COPY package.json ./package.json
RUN npm install --omit=dev && npm cache clean --force

COPY db.mjs ./db.mjs
COPY connectHub.mjs ./connectHub.mjs
COPY routes.mjs ./routes.mjs
COPY server.mjs ./server.mjs

EXPOSE 8104

USER node

CMD ["node", "server.mjs"]
