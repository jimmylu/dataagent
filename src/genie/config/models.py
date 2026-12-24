from langchain_openai import ChatOpenAI

from genie.config.settings import Settings


def build_model(settings: Settings) -> ChatOpenAI:
    """MiniMax through its OpenAI-compatible endpoint.

    Do not pass temperature: MiniMax models fix it at 1.
    Do not use the "openai:" string prefix: it resolves to the OpenAI Responses API.
    """
    return ChatOpenAI(
        model=settings.model,
        base_url=settings.minimax_base_url,
        api_key=settings.minimax_api_key,
    )
