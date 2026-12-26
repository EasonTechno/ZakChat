# ZakChat MobileIMSDK sidecar (MobileIMSDKServer_Open v6.4, Apache-2.0).
# Build: docker build -t zakchat/mobileimsdk-gateway:dev infra/mobileimsdk-gateway
FROM eclipse-temurin:17-jdk AS builder
ARG MIMS_COMMIT=00d9eff4a04be738b7b0a1ba5c51b4a2c5e432e0
WORKDIR /build
RUN apt-get update \
    && apt-get install -y --no-install-recommends curl ca-certificates \
    && rm -rf /var/lib/apt/lists/*
RUN mkdir -p libs \
    && cd libs \
    && for f in MobileIMSDKServer.jar gson-2.8.6.jar log4j-api-2.17.0.jar \
        log4j-core-2.17.0.jar log4j-slf4j-impl-2.17.0.jar \
        slf4j-api-1.7.30.jar netty-all-4.1.50.Final.jar; do \
        curl -fsSL -o "$f" \
          "https://raw.githubusercontent.com/JackJiang2011/MobileIMSDK/${MIMS_COMMIT}/sdk_binary/Server/$f"; \
    done
COPY src ./src
RUN mkdir -p out \
    && javac -encoding UTF-8 -cp "libs/*" -d out $(find src -name '*.java') \
    && cp src/log4j2.xml out/log4j2.xml

FROM eclipse-temurin:17-jre
RUN apt-get update \
    && apt-get install -y --no-install-recommends curl \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd -r -g 10001 zakchat \
    && useradd -r -u 10001 -g zakchat -M zakchat
WORKDIR /app
COPY --from=builder /build/libs /app/libs
COPY --from=builder /build/out /app/out
ENV IM_TCP_PORT=8901 \
    IM_HTTP_PORT=8099 \
    IM_TCP_FRAME_MAX=65536 \
    IM_USE_TLS=false \
    JAVA_OPTS="-Xms128m -Xmx256m"
EXPOSE 8901 8099
USER 10001:10001
ENTRYPOINT ["sh", "-c", "exec java $JAVA_OPTS -cp '/app/out:/app/libs/*' zakchat.im.ZakGatewayLauncher"]
