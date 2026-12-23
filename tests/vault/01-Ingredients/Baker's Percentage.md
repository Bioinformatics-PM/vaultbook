---
prerequisites: ["[[Flour]]"]
---
# Baker's Percentage

> [!abstract]
> Every ingredient is written as a share of the weight of flour.

## Definition

The percentage of an ingredient of weight $w_i$ in a dough with a weight of flour $w_f$ is

$$p_i = 100 \times \frac{w_i}{w_f}, \qquad \sum_i p_i > 100.$$

It builds on [[Flour#Definition]], and [[Fermentation]] uses it.

> [!tip] In plain words
> Divide the weight of the ingredient by the weight of the flour.

> [!warning] "The percentages add up to 100"
> Flour alone is already 100.

## In code

```python
def percentage(weight, flour):
    return 100 * weight / flour
```

## Exercises

> [!question] Exercise 1 (L1)
> A dough has 500 g of flour and 350 g of water. What is the percentage of water?

> [!success]- Solution
> $100 \times 350 / 500 = 70$.

> [!question] Exercise 2 (L1)
> How much salt is 2% of 500 g of flour?

> [!success]- Solution
> 10 g.
