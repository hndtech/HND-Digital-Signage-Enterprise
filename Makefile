.PHONY: build push deploy

DOCKER_USER=yovanggaanandhika
BACKEND_IMAGE=$(DOCKER_USER)/dka-sigma:core-v1
FRONTEND_IMAGE=$(DOCKER_USER)/dka-sigma:ui-v1
PLATFORMS=linux/amd64,linux/arm64

build:
	@echo "Building local backend image..."
	docker build -t $(BACKEND_IMAGE) ./backend
	@echo "Building local frontend image..."
	docker build -f frontend/Dockerfile -t $(FRONTEND_IMAGE) .

push:
	@echo "Building and pushing backend image..."
	docker buildx build --platform $(PLATFORMS) -t $(BACKEND_IMAGE) --push ./backend
	@echo "Building and pushing frontend image..."
	docker buildx build --platform $(PLATFORMS) -f frontend/Dockerfile -t $(FRONTEND_IMAGE) --push .

push-frontend:
	@echo "Building and pushing frontend image..."
	docker buildx build --platform $(PLATFORMS) -f frontend/Dockerfile -t $(FRONTEND_IMAGE) --push .

deploy:
	@echo "Deploying to production..."
	docker compose -f compose.production.yml up -d
