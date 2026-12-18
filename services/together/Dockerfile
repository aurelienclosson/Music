# Étape 1 : Construction TypeScript
FROM node:22-alpine AS builder

WORKDIR /app

COPY package.json ./package.json
COPY tsconfig.json ./tsconfig.json
RUN npm install

COPY src ./src
RUN npm run build

# Étape 2 : Image d'exécution minimale
FROM node:22-alpine AS runner

WORKDIR /app

ENV NODE_ENV=production
ENV PORT=8080
ENV HOST=0.0.0.0

COPY package.json ./package.json
RUN npm install --omit=dev && npm cache clean --force

COPY --from=builder /app/build ./build

EXPOSE 8080

USER node

CMD ["node", "build/server.js"]
