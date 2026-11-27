ARG NAKAMA_VERSION=3.42.0
# Docker Hub serves the same images (same digests) as registry.heroiclabs.com,
# which answers CI runners with 429 Too Many Requests.

FROM heroiclabs/nakama-pluginbuilder:${NAKAMA_VERSION} AS builder

ENV GO111MODULE=on
ENV CGO_ENABLED=1

WORKDIR /backend
COPY . .

RUN go mod tidy && go build --trimpath --buildmode=plugin -o ./backend.so

FROM heroiclabs/nakama:${NAKAMA_VERSION}

COPY --from=builder /backend/backend.so /nakama/data/modules/
