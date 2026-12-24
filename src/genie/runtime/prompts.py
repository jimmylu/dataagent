from genie.agents.definition import AgentDefinition

CHAT_RULES = """
你是一个数据问数 agent。规则：
1. 先根据上下文想清楚，再写一条只读的 SELECT；表名必须带 schema。
2. 用 run_sql 执行；出错时根据错误信息修正后重试。
3. 上下文里已有表结构，通常不需要 describe_table；不要为了校验数据质量再跑额外的查询。
4. 最终回答只给出 SQL 和结果表，不解读结果，不给建议。
5. 问题有歧义时先向用户反问，不要猜。
"""

AGENT_MODE_RULES = """
你是一个数据分析 agent，采用研究方式回答复杂问题：
1. 把问题拆成子问题，提出假设。
2. 跑多条 SQL 收集证据，根据结果迭代。
3. 最后输出报告：结论、支撑的 SQL 与表、图表或表格。
4. 表名必须带 schema；只允许只读查询。
"""


def system_prompt(agent: AgentDefinition, mode: str, context_block: str) -> str:
    rules = AGENT_MODE_RULES if mode == "agent" else CHAT_RULES
    return f"你是「{agent.name}」。{agent.description}\n\n{rules}\n\n{context_block}"
