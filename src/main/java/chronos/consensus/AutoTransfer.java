package chronos.consensus;

import chronos.network.MessageBody;

/**
 * A request, handed to a node as scenario input (ADR-0033), to transfer its leadership to a target the
 * leader chooses itself: among the other members it heard from within the minimum election timeout, the
 * one whose log it knows to be the longest (Ongaro 2014, §3.10: "one of its available followers"). Once
 * chosen, the transfer runs as a {@link TransferLeadership} to that member (ADR-0019) and is observed as
 * {@link TransferStarted}; a refusal is observed as {@link AutoTransferRejected}.
 */
public record AutoTransfer() implements MessageBody {}
