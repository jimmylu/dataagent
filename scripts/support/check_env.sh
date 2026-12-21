
# Check environment variables

echo "Checking environment variables..."

OPENAI_KEY_MISSING=false
ANTHROPIC_KEY_MISSING=false

# API key may also live in src/main/resources/secrets.properties (git-ignored)
CHECK_ENV_DIR="${SCRIPT_DIR:-$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)}"
SECRETS_FILE="$CHECK_ENV_DIR/../../src/main/resources/secrets.properties"
SECRETS_API_KEY=""
if [ -f "$SECRETS_FILE" ]; then
    SECRETS_API_KEY=$(grep -E '^[[:space:]]*embabel\.agent\.platform\.models\.openai\.api-key[[:space:]]*=' "$SECRETS_FILE" | tail -n 1 | sed -E 's/^[^=]*=[[:space:]]*//' | tr -d '\r')
fi

if [ -z "${OPENAI_API_KEY}" ] && [ -z "$SECRETS_API_KEY" ]; then
    echo "OPENAI_API_KEY environment variable is not set and no key found in $SECRETS_FILE"
    echo "OpenAI-compatible models will not be available"
    echo "Get a MiniMax API key at https://platform.minimax.cn/console/plan"
    echo "Please set it in src/main/resources/secrets.properties or with: export OPENAI_API_KEY=your_api_key"
    OPENAI_KEY_MISSING=true
else
    echo "API key set: OpenAI-compatible models are available"
fi

if [ -z "${ANTHROPIC_API_KEY}" ]; then
    echo "ANTHROPIC_API_KEY environment variable is not set"
    echo "Claude models will not be available"
    echo "Get an API key at https://www.anthropic.com/api"
    echo "Please set it with: export ANTHROPIC_API_KEY=your_api_key"
    ANTHROPIC_KEY_MISSING=true
else
    echo "ANTHROPIC_API_KEY set: Claude models are available"
fi

if [ "$OPENAI_KEY_MISSING" = true ] && [ "$ANTHROPIC_KEY_MISSING" = true ]; then
    echo "ERROR: Both OPENAI_API_KEY and ANTHROPIC_API_KEY are missing."
    echo "At least one API key is required to use language models."
    echo "Please set at least one of these keys before running the application."
    exit 1
fi
